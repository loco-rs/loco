//! Unit B2 (D184): the `belongs_to_associations_test` remainder.
use crate::common::gap;
use loco_orm::NewRow;
use loco_orm_conformance::ar::assoc::ah::{AhEssay, AhEssayRaw, AhEssayWriter};
use loco_orm_conformance::ar::assoc::b2::*;
use loco_orm_conformance::ar::assoc::e3::PkClient;
use loco_orm_conformance::ar::assoc::e3::{EAddress, EAuthor, ETreeComment};
use loco_orm_conformance::ar::assoc::k1::Toy;
use loco_orm_conformance::ar::assoc::n1::Sponsor;
use loco_orm_conformance::ar::assoc::n1::{Member, MemberSponsor};
use loco_orm_conformance::ar::assoc::z1::Car;
use loco_orm_conformance::ar::assoc::Account;
use loco_orm_conformance::ar::assoc::Author;
use loco_orm_conformance::ar::assoc::{AsRails, Client, Company};
use loco_orm_conformance::ar::assoc::{Invoice, LineItem};
use loco_orm_conformance::oracle::{check_held, check_instants, unchecked, Instants};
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

/// Rails counts the `SAVEPOINT` / `RELEASE` of a write's transaction; `capture` leaves it out.
const WRAP: usize = 2;

async fn replies_count(id: Id<BTopic>, tx: &impl Primary) -> i64 {
    i64::from(
        BTopic::find(id)
            .on(tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    )
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::find(3).on(&tx).await.unwrap();
    // `assert_queries_match(/LIMIT/)` around `client.firm` (twice): Rails records `nil` when
    // every statement matches, and it fails when there is no statement at all.
    let (firm, sql) = capture(client.related(Client::firm).first().on(&tx)).await;
    let firm = firm.unwrap().expect("the client's firm");
    let limited = !sql.statements.is_empty() && sql.statements.iter().all(|s| s.contains("LIMIT"));
    check("L51", &(!limited).then_some(true));
    check("L51/0:assert_equal", &AsRails(&firm));
    check("L51/2:assert_equal", &firm.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_touch() {
    if gap("counter-cache-in-memory") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = BTopic::new()
        .set(BTopic::title, "topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `topic.replies_count` of the topic in hand, not read again.
    check("L775", &topic.replies_count);
    check("L776", &after_touch_called(*topic.id.get()));
    // `Reply.create!(topic_with_primary_key: topic)`: the parent is given as a record, so its
    // `after_touch` runs (Rails `target.increment!(touch:)` on a loaded target, D3100).
    let reply = Graph::create(
        BReply::new()
            .set(BReply::title, "blah!")
            .set(BReply::type_, "Reply"),
    )
    .belongs_to(BReply::topic_with_primary_key, Graph::of(&topic))
    .save()
    .on(&tx)
    .await
    .unwrap();
    check("L780", &topic.replies_count);
    check("L781", &after_touch_called(*topic.id.get()));
    reply
        .destroy_with(BReply::topic_with_primary_key, &topic)
        .on(&tx)
        .await
        .unwrap();
    check("L785", &topic.replies_count);
    check("L786", &after_touch_called(*topic.id.get()));
}

/// `Topic.count`-style difference of a counter column read back from the table.
async fn children_count(id: Id<ETreeComment>, tx: &impl Primary) -> i64 {
    i64::from(
        ETreeComment::find(id)
            .on(tx)
            .await
            .unwrap()
            .children_count
            .unwrap(),
    )
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dependency_should_halt_parent_destruction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = UndestroyableAuthor::new()
        .set(UndestroyableAuthor::name, "Test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = DestroyableBook::new()
        .set(DestroyableBook::author_id, author.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = three(&tx).await;
    // `assert_not book.destroy`: the halted author takes the book's delete back.
    let halted = book.destroy().on(&tx).await.unwrap_err();
    check_held(
        "L1260/0:refute",
        &["refute"],
        matches!(halted, Error::Aborted { .. } | Error::NotDestroyed { .. }),
    );
    let after = three(&tx).await;
    check("L1260#0", &(after.0 - before.0));
    check("L1260#0", &(after.1 - before.1));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dependency_should_halt_parent_destruction_with_cascaded_three_levels(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = UndestroyableAuthor::new()
        .set(UndestroyableAuthor::name, "Test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = DestroyableBook::new()
        .set(DestroyableBook::author_id, author.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let essay = EssayDestroy::new()
        .set(EssayDestroy::book_id, book.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = three(&tx).await;
    let id = essay.id;
    let halted = essay.destroy().on(&tx).await.unwrap_err();
    check_held(
        "L1270/0:refute",
        &["refute"],
        matches!(halted, Error::Aborted { .. } | Error::NotDestroyed { .. }),
    );
    // `assert_not essay.destroyed?`: its row is there.
    let stored = EssayDestroy::filter(EssayDestroy::id.eq(id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L1270/2:refute", &!stored);
    let after = three(&tx).await;
    check("L1270#0", &(after.0 - before.0));
    check("L1270#0", &(after.1 - before.1));
    check("L1270#0", &(after.2 - before.2));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_destroy_linked_models() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let address = EAddress::new().create().on(&tx).await.unwrap();
    let author = EAuthor::new()
        .set(EAuthor::name, "Author")
        .set(EAuthor::author_address_id, address.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (address_id, author_id) = (address.id, author.id);
    author.destroy().on(&tx).await.unwrap();
    let address_left = EAddress::query()
        .filter(EAddress::id.eq(address_id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L1930", &address_left);
    let author_left = EAuthor::query()
        .filter(EAuthor::id.eq(author_id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L1931", &author_left);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_field_name_same_as_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let computer = BComputer::find(Id::new(1)).on(&tx).await.unwrap();
    let developer = computer
        .related(BComputer::developer)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L983", &developer);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_id_assigning() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comment = ETreeComment::new()
        .set(ETreeComment::post_id, 1)
        .set(ETreeComment::body, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let parent = ETreeComment::find(Id::new(1)).on(&tx).await.unwrap();
    check("L1579", &children_count(parent.id, &tx).await);
    comment
        .change()
        .set(ETreeComment::parent_id, parent.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1583", &children_count(parent.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_setting_foreign_key_after_nil_target_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::new();
    let nothing = client
        .clone()
        .related(Client::firm_with_basic_id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    // A client with no key has no firm.
    check_held("L958#0", &["assert_equal"], nothing.is_none());
    let firm = client
        .set(Client::firm_id, Id::new(1))
        .related(Client::firm_with_basic_id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L958#0", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dont_find_target_when_foreign_key_is_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tagging = BTagging::find(Id::new(2)).on(&tx).await.unwrap();
    let (_, sql) = capture(tagging.related(BTagging::super_tag).first().on(&tx)).await;
    check("L972", &sql.statements.len());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dont_find_target_when_saving_foreign_key_after_stale_association_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::new()
        .set(Client::name, "Test client")
        .set(Client::firm_id, Id::new(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let firm = Company::new()
        .set(Company::name, "Test firm")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The client holds the firm it was created with when the key changes.
    let client = Client::query()
        .includes(Client::firm_with_basic_id)
        .find(client.id)
        .on(&tx)
        .await
        .unwrap();
    client
        .firm_with_basic_id()
        .expect("the firm read with the client");
    let (_, sql) = capture(
        client
            .into_model()
            .change()
            .set(Client::firm_id, firm.id)
            .update()
            .on(&tx),
    )
    .await;
    check("L978", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_natural_assignment_with_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let apple = Company::new()
        .set(Company::name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = PkClient::new()
        .set(PkClient::name, "Primary key client")
        .set(PkClient::type_, "Client")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = citibank
        .assoc(PkClient::firm_with_primary_key)
        .set(&apple)
        .on(&tx)
        .await
        .unwrap();
    let citibank = PkClient::find(citibank.id).on(&tx).await.unwrap();
    check("L318", &citibank.firm_name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_before_child_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1).on(&tx).await.unwrap();
    // `final_cut.firm = firm` before `save`: the key goes into the insert.
    let final_cut = Graph::create(Client::new().set(Client::name, "Final Cut"))
        .belongs_to(Client::firm, Graph::of(&firm));
    unchecked(
        "L926",
        &["refute_predicate"],
        "a graph of a new record is no stored `Client`: the type says so",
    );
    let saved = final_cut.save().on(&tx).await;
    check("L927", &saved.is_ok());
    let final_cut = saved.unwrap();
    check_held(
        "L928",
        &["assert_predicate"],
        Client::filter(Client::id.eq(final_cut.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check_held(
        "L929",
        &["assert_predicate"],
        Company::filter(Company::id.eq(firm.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let found = final_cut
        .related(Client::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L930", &found.as_ref().map(AsRails));
    let reloaded = final_cut
        .assoc(Client::firm)
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check("L932", &reloaded.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_before_child_saved_with_primary_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1).on(&tx).await.unwrap();
    let final_cut = Graph::create(
        PkClient::new()
            .set(PkClient::name, "Final Cut")
            .set(PkClient::type_, "Client"),
    )
    .belongs_to(PkClient::firm_with_primary_key, Graph::of(&firm));
    unchecked(
        "L939",
        &["refute_predicate"],
        "a graph of a new record is no stored `Client`: the type says so",
    );
    let saved = final_cut.save().on(&tx).await;
    check("L940", &saved.is_ok());
    let final_cut = saved.unwrap();
    check_held(
        "L941",
        &["assert_predicate"],
        PkClient::filter(PkClient::id.eq(final_cut.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check_held(
        "L942",
        &["assert_predicate"],
        Company::filter(Company::id.eq(firm.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let found = final_cut
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L943", &found.as_ref().map(AsRails));
    let reloaded = final_cut
        .assoc(PkClient::firm_with_primary_key)
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check("L945", &reloaded.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let toy = Toy::new().create().on(&tx).await.unwrap();
    let sponsor = ToySponsor::new()
        .set(ToySponsor::sponsorable, toy.toy_id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = ToySponsor::query()
        .filter(ToySponsor::id.eq(sponsor.id))
        .includes(ToySponsor::sponsorable)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let ToySponsorableRecord::Toy(found) = loaded.sponsorable();
    check("L1604", &AsToy(found));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_destroying_child_with_unloaded_parent_and_foreign_key_and_touch_is_possible_with_has_many_inversing(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = BBook::new().create().on(&tx).await.unwrap();
    let citation = BCitation::new()
        .set(BCitation::book1_id, book.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = BCitation::query().count().on(&tx).await.unwrap() as i64;
    BCitation::find(citation.id)
        .on(&tx)
        .await
        .unwrap()
        .destroy()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1339",
        &(BCitation::query().count().on(&tx).await.unwrap() as i64 - before),
    );
}

/// `CommentWithAfterCreateUpdate`: `after_create { update(body: "bar") }`, with the counters of its post
/// and of its parent.
#[model(table_name = "comments", callbacks)]
#[belongs_to(post: BPost, counter_cache = legacy_comments_count)]
#[belongs_to(parent: UpdatedOnCreate, foreign_key = parent_id, counter_cache = children_count)]
pub struct UpdatedOnCreate {
    pub id: Id<UpdatedOnCreate>,
    pub post_id: Id<BPost>,
    pub body: String,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<Id<UpdatedOnCreate>>,
}

impl Callbacks for UpdatedOnCreate {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> loco_orm::Result<()> {
        if op == Op::Create {
            self.clone()
                .change()
                .set(Self::body, "bar")
                .update_in_hook()
                .on(db)
                .await?;
        }
        Ok(())
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_multiple_counter_cache_with_after_create_update(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parent = BComment::find(Id::new(1)).on(&tx).await.unwrap();
    let before = children_of(parent.id, &tx).await;
    let created = UpdatedOnCreate::new()
        .set(UpdatedOnCreate::body, "foo")
        .set(UpdatedOnCreate::post_id, Id::new(1))
        .set(UpdatedOnCreate::parent_id, Id::new(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The hook ran, and its update did not count again.
    let stored = created.reload().on(&tx).await.unwrap();
    if stored.body != "bar" {
        panic!("the `after_create` update did not run: {}", stored.body);
    }
    let comments = BPost::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap()
        .legacy_comments_count;
    check("L1674/1:assert_equal", &comments);
    let after = children_of(parent.id, &tx).await;
    check("L1674/4:assert_equal", &after);
    check("L1674", &(after - before));
}

async fn children_of(id: Id<BComment>, tx: &impl Primary) -> i64 {
    i64::from(
        BComment::find(id)
            .on(tx)
            .await
            .unwrap()
            .children_count
            .unwrap(),
    )
}

async fn three(tx: &impl Primary) -> (i64, i64, i64) {
    (
        UndestroyableAuthor::query().count().on(tx).await.unwrap() as i64,
        DestroyableBook::query().count().on(tx).await.unwrap() as i64,
        EssayDestroy::query().count().on(tx).await.unwrap() as i64,
    )
}

fn now() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_without_updated_at_attributes(
) {
    let cx = Cx::frozen_travelling(FIXTURES).await;
    let tx = cx.tx().await;
    check("L845", &LineItem::has_attribute("updated_at"));
    let item = LineItem::new().create().on(&tx).await.unwrap();
    let invoice = Invoice::new().create().on(&tx).await.unwrap();
    let item = item
        .change()
        .set(LineItem::invoice_id, invoice.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let invoice = invoice.reload().on(&tx).await.unwrap();
    let initial = invoice.updated_at.unwrap();
    // `travel(1.second) { line_item.touch }`
    cx.travel(chrono::Duration::seconds(1));
    item.touch().on(&tx).await.unwrap();
    let after = invoice.reload().on(&tx).await.unwrap().updated_at.unwrap();
    check_instants("L854", Instants::NotEqual, initial, after);
}

// ---- DeprecatedBelongsToAssociationsTest: the `dependent:` rows ----------------------------

type Uses = std::sync::Arc<std::sync::Mutex<Vec<loco_orm::AssociationUse>>>;

/// `Associations::Deprecation.report` as the hook of `Db::on_deprecated_association`.
fn watch(cx: &Cx) -> Uses {
    cx.db()
        .set_deprecated_associations(loco_orm::DeprecatedAssociations::mode(
            loco_orm::DeprecationMode::Notify,
        ));
    let uses = Uses::default();
    let sink = std::sync::Arc::clone(&uses);
    cx.db()
        .on_deprecated_association(move |u, _| sink.lock().unwrap().push(*u));
    uses
}

/// `@car = DATS::Car.first; @bulb = @car.create_bulb!(..)`.
async fn bulb_setup(tx: &Transaction<'_>) -> (Car, DBulb) {
    let car = Car::query()
        .order(Car::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    let bulb = DBulb::new()
        .set(DBulb::car_id, car.id)
        .set(DBulb::name, "for belongs_to deprecated test suite")
        .create()
        .on(tx)
        .await
        .unwrap();
    (car, bulb)
}

async fn car_destroyed(car: &Car, tx: &Transaction<'_>) -> bool {
    Car::query()
        .filter(Car::id.eq(car.id))
        .first()
        .on(tx)
        .await
        .unwrap()
        .is_none()
}

#[tokio::test]
async fn associations__belongs_to_associations__test_parent_destroy_not_deprecated() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let (car, bulb) = bulb_setup(&tx).await;
    let uses = watch(&cx);
    bulb.destroy().on(&tx).await.unwrap();
    let seen = std::mem::take(&mut *uses.lock().unwrap());
    check(
        "L2087",
        &seen
            .iter()
            .any(|u| u.association == "car" && u.model == "DBulb"),
    );
    check("L2090", &car_destroyed(&car, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_parent_destroy_deprecated() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let (car, bulb) = bulb_setup(&tx).await;
    let uses = watch(&cx);
    bulb.destroy().on(&tx).await.unwrap();
    let seen = std::mem::take(&mut *uses.lock().unwrap());
    check(
        "L2094",
        &seen.iter().any(|u| {
            u.association == "deprecated_car"
                && u.model == "DBulb"
                && u.context == loco_orm::UseContext::Dependent
        }),
    );
    check("L2097", &car_destroyed(&car, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_setting_foreign_key_after_nil_target_loaded(
) {
    use loco_orm_conformance::ar::assoc::ag::{AgSponsor, AgSponsorable, AgSponsorableRecord};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let load = async |id| {
        AgSponsor::query()
            .filter(AgSponsor::id.eq(id))
            .includes(AgSponsor::sponsorable)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
    };
    let sponsor = AgSponsor::new().create().on(&tx).await.unwrap();
    let sponsor = load(sponsor.id).await;
    check_held("L967#0", &["assert_equal"], sponsor.sponsorable().is_none());
    let sponsor = sponsor
        .change()
        .set(AgSponsor::sponsorable, AgSponsorable::AhMember(Id::new(1)))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let sponsor = load(sponsor.id).await;
    let found = sponsor
        .sponsorable()
        .map(|AgSponsorableRecord::AhMember(m)| m);
    check("L967#0", &found);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_optional_relation() {
    let _cx = Cx::new(FIXTURES).await;
    // `belongs_to :company, optional: true`: `model.new.valid?` without a company.
    check("L158", &Account::new().validate().is_ok());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_new_record_with_foreign_key_but_no_object() {
    // `Client.new("firm_id" => 1).firm_with_basic_id`: the draft's key reads the firm.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Client::new()
        .set(Client::firm_id, Id::new(1))
        .related(Client::firm_with_basic_id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L950", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_foreign_type_field_updating(
) {
    use loco_orm_conformance::ar::assoc::ag::AgSponsor;
    use loco_orm_conformance::ar::assoc::ah::AhMember;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let stored_type = async |id: i64| {
        Sponsor::find(Id::new(id))
            .on(&tx)
            .await
            .unwrap()
            .sponsorable_type
    };
    let member = AhMember::new().create().on(&tx).await.unwrap();
    let sponsor = Graph::create(AgSponsor::new())
        .belongs_to_morph(AgSponsor::sponsorable, Graph::of(&member))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1114", &stored_type(*sponsor.id.get()).await);
    // A member that is not stored yet: the save writes it first.
    let sponsor = Graph::create(AgSponsor::new())
        .belongs_to_morph(AgSponsor::sponsorable, AhMember::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1120", &stored_type(*sponsor.id.get()).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_primary_key_foreign_type_field_updating(
) {
    // `essay.writer = author` over `primary_key: :name` names the author's kind.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let stored_type = async |id: i64| {
        AhEssayRaw::find(Id::new(id))
            .on(&tx)
            .await
            .unwrap()
            .writer_type
    };
    let author = Author::new()
        .set(Author::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let essay = Graph::create(AhEssay::new())
        .belongs_to_morph(AhEssay::writer, Graph::of(&author))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1128", &stored_type(*essay.id.get()).await);
    // An author that is not stored yet: the save writes it first.
    let essay = Graph::create(AhEssay::new())
        .belongs_to_morph(AhEssay::writer, Author::new().set(Author::name, "New"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1134", &stored_type(*essay.id.get()).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_updates_foreign_id_field_for_new_and_saved_records(
) {
    use loco_orm_conformance::ar::assoc::ag::{AgSponsor, AgSponsorable};
    use loco_orm_conformance::ar::assoc::ah::AhMember;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = AhMember::new().create().on(&tx).await.unwrap();
    // `sponsor.sponsorable = saved_member`, read before any save.
    let sponsor = AgSponsor::new()
        .set(AgSponsor::sponsorable, AgSponsorable::AhMember(member.id))
        .unsaved(&tx)
        .await
        .unwrap();
    check(
        "L1143",
        &sponsor
            .attributes()
            .into_iter()
            .find(|(name, _)| *name == "sponsorable_id")
            .map(|(_, id)| loco_orm_conformance::ser::bind(&id)),
    );
    // The attached member that is not stored has no key to hand the sponsor.
    let sponsor =
        Graph::create(AgSponsor::new()).belongs_to_morph(AgSponsor::sponsorable, AhMember::new());
    let link = sponsor.assigned_morph(AgSponsor::sponsorable);
    let key = link.iter().find(|(column, _)| *column == "sponsorable_id");
    let key = key.expect("the key column the member sets").1.as_ref();
    check("L1146", &key.map(loco_orm_conformance::ser::bind));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_updates_foreign_id_field_for_new_and_saved_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::new()
        .set(Company::name, "Saved")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `client.firm = saved_firm`, read before any save.
    let client = Client::new().set(Client::firm, &firm);
    check(
        "L1155",
        &client.attribute(Client::client_of).map(|id| *id.get()),
    );
    let client = Graph::create(Client::new()).belongs_to(Client::firm, Company::new());
    let link = client.assigned_link(Client::firm);
    check_held(
        "L1158#0",
        &["assert_nil"],
        link.len() == 1 && link[0].0 == "client_of",
    );
    check("L1158#0", &link[0].1.as_ref().map(|key| format!("{key:?}")));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_primary_key_updates_foreign_id_field_for_new_and_saved_records(
) {
    // `essay.writer_id` is the author's `name`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new()
        .set(Author::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let essay = Graph::create(AhEssay::new())
        .belongs_to_morph(AhEssay::writer, Graph::of(&author))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let stored = AhEssayRaw::find(Id::new(*essay.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1167", &stored.writer_id);
    let essay = Graph::create(AhEssay::new()).belongs_to_morph(AhEssay::writer, Author::new());
    let link = essay.assigned_morph(AhEssay::writer);
    let key = link.iter().find(|(column, _)| *column == "writer_id");
    let key = key.expect("the key column the author sets").1.as_ref();
    check("L1170", &key.map(loco_orm_conformance::ser::bind));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_touch_notifies_on_destroy_not_deprecated() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let (car, bulb) = bulb_setup(&tx).await;
    let uses = watch(&cx);
    bulb.destroy().on(&tx).await.unwrap();
    let seen = std::mem::take(&mut *uses.lock().unwrap());
    check("L2123", &seen.iter().any(|u| u.association == "car"));
    check("L2126", &car_destroyed(&car, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_touch_notifies_on_destroy_deprecated() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let (car, bulb) = bulb_setup(&tx).await;
    let uses = watch(&cx);
    bulb.destroy().on(&tx).await.unwrap();
    let seen = std::mem::take(&mut *uses.lock().unwrap());
    check(
        "L2130",
        &seen.iter().any(|u| {
            u.association == "deprecated_car"
                && u.model == "DBulb"
                && u.context == loco_orm::UseContext::Touch
        }),
    );
    check("L2133", &car_destroyed(&car, &tx).await);
}

// ---- a required `belongs_to`: `errors.details[:company] == [{ error: :blank }]` ------------

/// `belongs_to_required_by_default = false; belongs_to :company`: the key's type is optional.
#[model(table_name = "accounts")]
#[belongs_to(company: Company, foreign_key = firm_id)]
pub struct FirstModel {
    pub id: Id<FirstModel>,
    pub firm_id: Option<Id<Company>>,
}

/// `belongs_to_required_by_default = true; belongs_to :company`: the key is not optional.
#[model(table_name = "accounts")]
#[belongs_to(company: Company, foreign_key = firm_id)]
pub struct SecondModel {
    pub id: Id<SecondModel>,
    pub firm_id: Id<Company>,
}

/// The failures of a create that must not reach the database.
async fn refused(tx: &Transaction<'_>) -> loco_orm::error::ValidationErrors {
    let (made, sql) = capture(SecondModel::new().create().on(tx)).await;
    match made {
        Err(Error::Validation(errors)) if sql.statements.is_empty() => errors,
        other => panic!("expected a validation error, got {other:?}"),
    }
}

/// `errors.details[:company]`.
fn details(errors: &loco_orm::error::ValidationErrors) -> serde_json::Value {
    errors
        .details()
        .filter(|(name, _, _)| *name == "company")
        .map(|(_, kind, _)| serde_json::json!({ ":error": { "__sym": kind.code() } }))
        .collect()
}

#[tokio::test]
async fn associations__belongs_to_associations__test_optional_relation_can_be_set_per_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check_held(
        "L143",
        &["assert_predicate"],
        FirstModel::new().create().on(&tx).await.is_ok(),
    );
    let errors = refused(&tx).await;
    check_held(
        "L144",
        &["refute_predicate"],
        errors.full_messages() == ["Company must exist"],
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_not_optional_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let errors = refused(&tx).await;
    check_held("L174", &["refute_predicate"], !errors.is_empty());
    check("L175", &details(&errors));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_required_belongs_to_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let errors = refused(&tx).await;
    check_held("L191", &["refute_predicate"], !errors.is_empty());
    check("L192", &details(&errors));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_missing_attribute_error_is_raised_when_no_foreign_key_attribute(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::query()
        .select_partial(Client::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_err("L96", &client.related(Client::firm).map(|_| ()));
}

/// `validates :author_address, presence: true`: a required parent.
#[model(table_name = "authors")]
#[belongs_to(author_address: EAddress, required = always)]
pub struct AddressedAuthor {
    pub id: Id<AddressedAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<EAddress>>,
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_out_of_range_value_assigning() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `author.author_address_id = 9223372036854775808`: a typed key cannot be that number, an untyped value can.
    let author = AddressedAuthor::new()
        .set(AddressedAuthor::name, "Temp")
        .assign(
            AddressedAuthor::author_address_id,
            9_223_372_036_854_775_808_i128,
        )
        .unwrap();
    let address = author
        .clone()
        .related(AddressedAuthor::author_address)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1595", &address.map(|address| address.id));
    let errors = match author.create().on(&tx).await {
        Err(Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    check_held("L1596", &["refute_predicate"], !errors.is_empty());
    let details: serde_json::Value = errors
        .details()
        .filter(|(name, _, _)| *name == "author_address")
        .map(|(_, kind, _)| serde_json::json!({ ":error": { "__sym": kind.code() } }))
        .collect();
    check("L1597", &details);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_stale_tracking_doesn_t_care_about_the_type() {
    use loco_orm_conformance::ar::assoc::w1::WFirm;
    use loco_orm_conformance::ar::assoc::w2::BAccount;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let apple = WFirm::new()
        .set(WFirm::name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = BAccount::new()
        .set(BAccount::credit_limit, 10)
        .set(BAccount::firm_id, apple.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = citibank
        .related(BAccount::firm)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `citibank.firm_id = apple.id.to_s`: the key is the loaded firm's, whichever type it was given in.
    let change = citibank
        .change()
        .assign(BAccount::firm_id, apple.id.to_string())
        .unwrap();
    check_held(
        "L1640",
        &["refute_predicate"],
        change.attribute(BAccount::firm_id) == Some(loaded.id),
    );
}
