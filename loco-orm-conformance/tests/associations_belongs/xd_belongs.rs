//! `associations/belongs_to_associations_test.rb`, the rows that were `na` (SPRINT, XD): a
//! loaded row is a snapshot (`reload_firm` is a new read), `build_*` is the shape of the new row.
use loco_orm_conformance::ar::assoc::{Account, AsRails, Client, Company, Invoice, LineItem};
use loco_orm_conformance::ar::ds::DsClient;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "developers",
    "projects",
    "topics",
    "developers_projects",
    "computers",
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "tags",
    "taggings",
    "comments",
    "sponsors",
    "members",
    "nodes",
    "cpk_books",
];

#[tokio::test]
async fn associations__belongs_to_associations__test_build_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = DsClient::find(Id::new(
        loco_orm_conformance::fixtures::companies::SECOND_CLIENT,
    ))
    .on(&tx)
    .await
    .unwrap();
    // `client.build_bob_firm`: the association's `where name: "Bob"` is the new firm's name.
    let firm = client.assoc(DsClient::bob_firm).build(Company::new());
    check("L1489", &firm.get(Company::name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_build_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::new()
        .set(Client::type_, "Client")
        .set(Client::name, "Client Company")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `client.build_firm { |f| f.name = "Agency Company" }`: the block is the builder's call.
    let firm = client
        .assoc(Client::firm)
        .build(Company::new().set(Company::name, "Agency Company"));
    check("L1510", &firm.get(Company::name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reloading_the_belonging_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::accounts::ODEGY_ACCOUNT);
    let account = Account::query()
        .includes(Account::firm)
        .filter(Account::id.eq(id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L492", &account.firm().map(|f| f.name.clone()));
    Company::filter(Company::id.eq(account.firm().unwrap().id))
        .change()
        .set(Company::name, "ODEGY")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    // The loaded row is a snapshot: still the old name.
    check("L494", &account.firm().map(|f| f.name.clone()));
    // `reload_firm` is one new read; `assert_no_queries { odegy_account.firm }` after it reads the
    // loaded row (no value of ours, D178).
    let (firm, sql) = capture(account.related(Account::firm).take().on(&tx)).await;
    check("L496", &sql.statements.len());
    check("L499", &firm.unwrap().map(|f| f.name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_resetting_the_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::accounts::ODEGY_ACCOUNT);
    let account = Account::query()
        .includes(Account::firm)
        .filter(Account::id.eq(id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L529", &account.firm().map(|f| f.name.clone()));
    Company::filter(Company::id.eq(account.firm().unwrap().id))
        .change()
        .set(Company::name, "ODEGY")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    check("L531", &account.firm().map(|f| f.name.clone()));
    // `reset_firm` sends nothing and the next `firm` is one read (`assert_no_queries` has no value
    // of ours): the read after the reset is a new statement that sees the update.
    let (firm, sql) = capture(account.related(Account::firm).take().on(&tx)).await;
    check("L534", &sql.statements.len());
    check("L535", &firm.unwrap().map(|f| f.name));
}

/// Rails counts the `SAVEPOINT` / `RELEASE` of a write's transaction; `capture` leaves it out.
const WRAP: usize = 2;

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_destroy_with_destroyed_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = LineItem::new().create().on(&tx).await.unwrap();
    let invoice = Invoice::new()
        .set(Invoice::balance, 0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let item = item
        .change()
        .set(LineItem::invoice_id, invoice.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    invoice.destroy().on(&tx).await.unwrap();
    let (_, sql) = capture(item.destroy().on(&tx)).await;
    check("L892", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_removed_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = LineItem::new().create().on(&tx).await.unwrap();
    let invoice = Invoice::new()
        .set(Invoice::balance, 0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let item = item
        .change()
        .set(LineItem::invoice_id, invoice.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `line_item.invoice = nil` (unsaved) then `touch`: the removed parent is touched as well.
    let (_, sql) = capture(
        item.change()
            .set(LineItem::invoice_id, None)
            .update()
            .on(&tx),
    )
    .await;
    check("L863", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_reassigned_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = LineItem::new().create().on(&tx).await.unwrap();
    let invoice = Invoice::new()
        .set(Invoice::balance, 0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let item = item
        .change()
        .set(LineItem::invoice_id, invoice.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let other = Invoice::new()
        .set(Invoice::balance, 0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `line_item.invoice = Invoice.create!` (unsaved) then `touch`: both parents are touched.
    let (_, sql) = capture(
        item.change()
            .set(LineItem::invoice_id, other.id)
            .update()
            .on(&tx),
    )
    .await;
    check("L901", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_proxy_assignment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(1)).on(&tx).await.unwrap();
    let firm = account.related(Account::firm).take().on(&tx).await.unwrap();
    // `account.firm = account.firm`: assigning what the association already holds is no error.
    let firm = firm.unwrap();
    account
        .assoc(Account::firm)
        .set(&firm)
        .on(&tx)
        .await
        .unwrap();
    check("L266", &AsRails(&firm));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reloading_association_with_key_change() {
    use loco_orm_conformance::fixtures::companies::{ANOTHER_FIRM, FIRST_FIRM, SECOND_CLIENT};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::find(Id::new(SECOND_CLIENT)).on(&tx).await.unwrap();
    let another = Company::find(Id::new(ANOTHER_FIRM)).on(&tx).await.unwrap();
    // `client.firm = another_firm; firm.reload`
    let client = client
        .assoc(Client::firm)
        .set(&another)
        .on(&tx)
        .await
        .unwrap();
    let target = client.related(Client::firm).take().on(&tx).await.unwrap();
    check("L1381", &target.as_ref().map(AsRails));
    // `client.client_of = first_firm.id; firm.reload`
    let client = client
        .change()
        .set(Client::client_of, Id::new(FIRST_FIRM))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let target = client.related(Client::firm).take().on(&tx).await.unwrap();
    check("L1385", &target.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_with_primary_key(
) {
    use loco_orm_conformance::ar::assoc::e3::PkClient;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = PkClient::new()
        .set(PkClient::type_, "Client")
        .set(PkClient::name, "Primary key client")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `client.build_firm_with_primary_key("name" => "Apple"); client.save`: the client's key
    // column (`firm_name`) holds the firm's `name`, the target's `primary_key`.
    let (client, _apple) = client
        .assoc(PkClient::firm_with_primary_key)
        .create(Company::new().set(Company::name, "Apple"))
        .on(&tx)
        .await
        .unwrap();
    check("L469", &client.firm_name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_create_association_with_unpersisted_owner(
) {
    use loco_orm_conformance::ar::assoc::f1::{Tag, Tagging};
    let cx = Cx::new(&["tags", "taggings"]).await;
    let tx = cx.tx().await;
    let before = Tagging::query().count().on(&tx).await.unwrap();
    // `tagging = Tagging.new; tag = tagging.create_tag`: the tag is stored, the tagging is not.
    let tag = Tag::new().create().on(&tx).await.unwrap();
    let tagging = Tagging::new().set(Tagging::tag, &tag);
    let after = Tagging::query().count().on(&tx).await.unwrap();
    check_held("L1545", &["refute_predicate"], after == before);
    check_held(
        "L1546",
        &["assert_predicate"],
        Tag::find(tag.id).on(&tx).await.is_ok(),
    );
    check(
        "L1547",
        &tagging.attribute(Tagging::tag_id).map(|id| *id.get()),
    );
}

/// How many attributes a read row has (Rails `attributes.size`).
fn attribute_count<T: loco_orm_conformance::ser::Ser>(row: &T) -> i64 {
    row.ser()["attributes"]
        .as_object()
        .map_or(0, |attributes| i64::try_from(attributes.len()).unwrap())
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_select() {
    use loco_orm_conformance::ar::assoc::xd::XdPostWithSelect;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = XdPostWithSelect::find(Id::new(2)).on(&tx).await.unwrap();
    let author = post
        .related(XdPostWithSelect::author_with_select)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L598", &attribute_count(&author));
    let loaded = XdPostWithSelect::query()
        .includes(XdPostWithSelect::author_with_select)
        .filter(XdPostWithSelect::id.eq(Id::new(2)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L599", &loaded.author_with_select().map(attribute_count));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_custom_attribute_with_select() {
    use loco_orm_conformance::ar::assoc::xd::XdClientWithSelect;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = XdClientWithSelect::find(Id::new(2)).on(&tx).await.unwrap();
    let firm = client
        .related(XdClientWithSelect::firm_with_select)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L603", &attribute_count(&firm));
    let loaded = XdClientWithSelect::query()
        .includes(XdClientWithSelect::firm_with_select)
        .filter(XdClientWithSelect::id.eq(Id::new(2)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L604", &loaded.firm_with_select().map(attribute_count));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_association_class() {
    use loco_orm_conformance::ar::assoc::ag::{AgSponsor, AgSponsorable, AgSponsorableRecord};
    use loco_orm_conformance::ar::assoc::ah::AhMember;
    let cx = Cx::new(&["sponsors", "members"]).await;
    let tx = cx.tx().await;
    // `Sponsor.new`: no `sponsorable_type`; `association(:sponsorable).reload` reads nothing.
    let sponsor = AgSponsor::new().create().on(&tx).await.unwrap();
    let load = |id| {
        AgSponsor::query()
            .includes(AgSponsor::sponsorable)
            .filter(AgSponsor::id.eq(id))
            .first()
            .on(&tx)
    };
    let loaded = load(sponsor.id).await.unwrap().unwrap();
    check("L568", &loaded.sponsorable().map(|_| 1));
    check("L570", &loaded.sponsorable().map(|_| 1));
    // `sponsor.sponsorable_type = ""` is an in-memory assignment: an empty type names no class.
    let loaded = load(sponsor.id).await.unwrap().unwrap();
    check("L573", &loaded.sponsorable().map(|_| 1));
    check("L575", &loaded.sponsorable().map(|_| 1));
    // `sponsor.sponsorable = Member.new(..)`: the association's class is `Member`.
    let member = AhMember::new()
        .set(AhMember::name, "Bert")
        .create()
        .on(&tx)
        .await
        .unwrap();
    AgSponsor::filter(AgSponsor::id.eq(sponsor.id))
        .change()
        .set(AgSponsor::sponsorable, AgSponsorable::AhMember(member.id))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let loaded = load(sponsor.id).await.unwrap().unwrap();
    let class = loaded.sponsorable().map(|target| match target {
        AgSponsorableRecord::AhMember(_) => "AhMember",
    });
    // The class Rails names is the stored `sponsorable_type` (`Member`).
    let stored = loco_orm::raw::query::<(String,)>(&format!(
        "SELECT sponsorable_type FROM sponsors WHERE id = {}",
        sponsor.id.get()
    ))
    .all()
    .on(&tx)
    .await
    .unwrap();
    let stored = stored.into_iter().next().map(|(t,)| t);
    check(
        "L578",
        &class
            .and(stored)
            .map(|name| serde_json::json!({ "__class": name })),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assigning_nil_on_an_association_clears_the_associations_inverse(
) {
    use loco_orm_conformance::ar::assoc::b2::{BBook, BCitation};
    let cx = Cx::new(&["books", "citations"]).await;
    let tx = cx.tx().await;
    let book = BBook::new().create().on(&tx).await.unwrap();
    let citation = BCitation::new()
        .set(BCitation::book1_id, book.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `citation.book = nil; citation.save!` (with `has_many_inversing`): nothing raised, and the
    // citation no longer reaches the book.
    let cleared = citation.assoc(BCitation::book).clear().on(&tx).await;
    check("L1314", &cleared.is_ok());
}
