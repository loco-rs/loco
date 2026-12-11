//! `autosave_association_test.rb`: assigning a record before the owner is saved (D2534). A
//! `Graph` holds the assignment (`attached` is Rails' `firm.account` before the save); what the
//! save stored is read back. Whole-record values carry sequence ids and are not compared: the
//! ports check the scalar lines.
use loco_orm_conformance::ar::assoc::a5::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

async fn firms_named(name: &str, tx: &Transaction<'_>) -> i64 {
    Firm::query()
        .filter(Firm::name.eq(name))
        .count(tx)
        .await
        .unwrap()
}

async fn clients_named(name: &str, tx: &Transaction<'_>) -> i64 {
    Client::query()
        .filter(Client::name.eq(name))
        .count(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn autosave_association__test_assignment_before_parent_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `firm = Firm.new("name" => "GlobalMegaCorp"); firm.account = a = Account.find(1)`.
    let a = Account::find(1, &tx).await.unwrap();
    let graph = Graph::create(Firm::new().name("GlobalMegaCorp"))
        .has_one(Firm::account, Graph::update(a.clone().change()));
    check_held(
        "L251",
        &["refute_predicate"],
        firms_named("GlobalMegaCorp", &tx).await == 0,
    );
    check_held(
        "L252",
        &["assert_equal"],
        graph.attached(Firm::account) == 1,
    );
    check("L253", &graph.save(&tx).await.is_ok());
    let firm = Firm::find_by(Firm::name.eq("GlobalMegaCorp"), &tx)
        .await
        .unwrap()
        .unwrap();
    let account = Account::find(1, &tx).await.unwrap();
    check_held("L254", &["assert_equal"], account.firm_id == Some(firm.id));
    check_held("L256", &["assert_equal"], account.firm_id == Some(firm.id));
}

#[tokio::test]
async fn autosave_association__test_assignment_before_either_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `firm.account = a = Account.new("credit_limit" => 1000)`.
    let graph = Graph::create(Firm::new().name("GlobalMegaCorp"))
        .has_one(Firm::account, Account::new().credit_limit(1000));
    let accounts = || Account::query().filter(Account::credit_limit.eq(1000));
    check_held(
        "L262",
        &["refute_predicate"],
        firms_named("GlobalMegaCorp", &tx).await == 0,
    );
    check_held(
        "L263",
        &["refute_predicate"],
        accounts().count(&tx).await.unwrap() == 0,
    );
    check_held(
        "L264",
        &["assert_equal"],
        graph.attached(Firm::account) == 1,
    );
    check("L265", &graph.save(&tx).await.is_ok());
    let firm = Firm::find_by(Firm::name.eq("GlobalMegaCorp"), &tx)
        .await
        .unwrap();
    check_held("L266", &["assert_predicate"], firm.is_some());
    let account = accounts().first(&tx).await.unwrap();
    check_held("L267", &["assert_predicate"], account.is_some());
    let linked = account.map(|a| a.firm_id) == Some(firm.map(|f| f.id));
    check_held("L268", &["assert_equal"], linked);
    check_held("L270", &["assert_equal"], linked);
}

#[tokio::test]
async fn autosave_association__test_assignment_before_parent_saved_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `client = Client.first; apple = Firm.new("name" => "Apple"); client.firm = apple`.
    let client = Client::query()
        .filter(Client::type_.eq("Client"))
        .order_by(Client::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let graph = Graph::of(&client).belongs_to(Client::firm, Firm::new().name("Apple"));
    check_held("L425", &["assert_equal"], graph.attached(Client::firm) == 1);
    check_held(
        "L426",
        &["refute_predicate"],
        firms_named("Apple", &tx).await == 0,
    );
    check("L427", &graph.save(&tx).await.is_ok());
    // `apple.save`: saved with the client already.
    check("L428", &(firms_named("Apple", &tx).await == 1));
    check_held(
        "L429",
        &["assert_predicate"],
        firms_named("Apple", &tx).await == 1,
    );
    let apple = Firm::find_by(Firm::name.eq("Apple"), &tx)
        .await
        .unwrap()
        .unwrap();
    let client = Client::find(client.id, &tx).await.unwrap();
    check_held(
        "L430",
        &["assert_equal"],
        client.client_of == Some(apple.id),
    );
    check_held(
        "L432",
        &["assert_equal"],
        client.client_of == Some(apple.id),
    );
}

#[tokio::test]
async fn autosave_association__test_assignment_before_either_saved_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `final_cut = Client.new("name" => "Final Cut"); final_cut.firm = Firm.new("name" => "Apple")`.
    let graph = Graph::create(Client::new().name("Final Cut"))
        .belongs_to(Client::firm, Firm::new().name("Apple"));
    check_held(
        "L439",
        &["refute_predicate"],
        clients_named("Final Cut", &tx).await == 0,
    );
    check_held(
        "L440",
        &["refute_predicate"],
        firms_named("Apple", &tx).await == 0,
    );
    check("L441", &graph.save(&tx).await.is_ok());
    check_held(
        "L442",
        &["assert_predicate"],
        clients_named("Final Cut", &tx).await == 1,
    );
    check_held(
        "L443",
        &["assert_predicate"],
        firms_named("Apple", &tx).await == 1,
    );
    let apple = Firm::find_by(Firm::name.eq("Apple"), &tx)
        .await
        .unwrap()
        .unwrap();
    let client = Client::find_by(Client::name.eq("Final Cut"), &tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L444",
        &["assert_equal"],
        client.client_of == Some(apple.id),
    );
    check_held(
        "L446",
        &["assert_equal"],
        client.client_of == Some(apple.id),
    );
}

#[tokio::test]
async fn autosave_association__test_should_not_generate_validation_methods_for_has_one_associations_without_validate_true(
) {
    let _cx = Cx::new(FIXTURES).await;
    // `refute_respond_to @pirate, :validate_associated_records_for_non_validated_ship`: a `has_one`
    // without `validate: true` does not validate its record, so an invalid one is let through.
    let graph = Graph::create(Firm::new().name("GlobalMegaCorp"))
        .has_one(Firm::unautosaved_account, Account::new());
    check_held("L2367", &["refute_respond_to"], graph.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_should_not_generate_validation_methods_for_belongs_to_associations_without_validate_true(
) {
    let _cx = Cx::new(FIXTURES).await;
    // `refute_respond_to @pirate, :validate_associated_records_for_non_validated_parrot`.
    let graph = Graph::create(Account::new().credit_limit(1))
        .belongs_to(Account::unautosaved_firm, Firm::new());
    check_held("L2375", &["refute_respond_to"], graph.validate().is_ok());
}

use loco_orm_conformance::ar::assoc::xf3::*;

/// `member.save` with `member.organization` loaded, whose `save` raises: the loaded stored target
/// is the graph's attachment, and a `has_one :through` target is never saved by its owner.
#[tokio::test]
async fn autosave_association__test_should_not_has_one_through_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let org = Xf3Organization::new().create(&tx).await.unwrap();
    let member = Xf3Member::new().create(&tx).await.unwrap();
    Xf3MemberDetail::new()
        .organization_id(Some(org.id))
        .member_id(Some(member.id))
        .create(&tx)
        .await
        .unwrap();
    let loaded = member
        .related(Xf3Member::organization)
        .first(&tx)
        .await
        .unwrap();
    let outcome = Graph::of(&member).save(&tx).await;
    check_held(
        "L1889",
        &["assert_nothing_raised"],
        loaded.is_some() && outcome.is_ok(),
    );
}
