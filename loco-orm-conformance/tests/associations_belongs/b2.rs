//! Unit B2 (D184): the `belongs_to_associations_test` remainder.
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
use loco_orm_conformance::oracle::{check_instants, Instants};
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
            .unwrap_or(0),
    )
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::find(3).on(&tx).await.unwrap();
    // `assert_queries_match(/LIMIT/)` around `client.firm` (twice): Rails records `nil` when
    // every statement matches.
    let (_firm, sql) = capture(client.related(Client::firm).first().on(&tx)).await;
    let unlimited = sql.statements.iter().any(|s| !s.contains("LIMIT"));
    check("L51", &unlimited.then_some(true));
    // The two `assert_equal`s inside the block are not recorded on their own lines: the
    // block's one assertion (L51) is the statement text.
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_touch() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = BTopic::new()
        .set(BTopic::title, "topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L775", &replies_count(topic.id, &tx).await);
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
    check("L780", &replies_count(topic.id, &tx).await);
    check("L781", &after_touch_called(*topic.id.get()));
    reply
        .destroy_with(BReply::topic_with_primary_key, &topic)
        .on(&tx)
        .await
        .unwrap();
    check("L785", &replies_count(topic.id, &tx).await);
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
            .unwrap_or(0),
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
    let (Error::Aborted { .. } | Error::NotDestroyed { .. }) = halted else {
        panic!("expected the halting dependent, got {halted}");
    };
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
    let halted = essay.destroy().on(&tx).await.unwrap_err();
    let (Error::Aborted { .. } | Error::NotDestroyed { .. }) = halted else {
        panic!("expected the halting dependent, got {halted}");
    };
    let after = three(&tx).await;
    check("L1270#0", &(after.0 - before.0));
    check("L1270#0", &(after.1 - before.1));
    check("L1270#0", &(after.2 - before.2));
    // `assert_not essay.destroyed?`: the third count above is the essay's own row.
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
    // A read is never cached, so the nil target read of `Client.new` leaves nothing behind.
    let client = Client::new()
        .set(Client::name, "c")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let client = client
        .change()
        .set(Client::firm_id, Id::new(1))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let firm = client
        .related(Client::firm_with_basic_id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L958", &firm.as_ref().map(AsRails));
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
    let (_, sql) = capture(
        client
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
    let final_cut = Client::new()
        .set(Client::name, "Final Cut")
        .set(Client::client_of, firm.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = final_cut
        .related(Client::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L930", &found.as_ref().map(AsRails));
    // `association(:firm).reload` is a plain read of the stored key (L932).
    let reloaded = Client::find(final_cut.id).on(&tx).await.unwrap();
    let found = Company::query()
        .filter(Company::id.eq(reloaded.client_of.unwrap()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L932", &found.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_before_child_saved_with_primary_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1).on(&tx).await.unwrap();
    let final_cut = PkClient::new()
        .set(PkClient::name, "Final Cut")
        .set(PkClient::type_, "Client")
        .set(PkClient::firm_name, firm.name.clone().unwrap())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = final_cut
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L943", &found.as_ref().map(AsRails));
    let final_cut = PkClient::find(final_cut.id).on(&tx).await.unwrap();
    let found = final_cut
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L945", &found.as_ref().map(AsRails));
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

#[tokio::test]
async fn associations__belongs_to_associations__test_multiple_counter_cache_with_after_create_update(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parent = BComment::find(Id::new(1)).on(&tx).await.unwrap();
    let before = children_of(parent.id, &tx).await;
    // `after_create { update(body: "bar") }`: the update that follows the create must not count again.
    let created = BComment::new()
        .set(BComment::body, "foo")
        .set(BComment::post_id, Id::new(1))
        .set(BComment::parent_id, parent.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    created
        .change()
        .set(BComment::body, "bar")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1674", &(children_of(parent.id, &tx).await - before));
}

async fn children_of(id: Id<BComment>, tx: &impl Primary) -> i64 {
    i64::from(
        BComment::find(id)
            .on(tx)
            .await
            .unwrap()
            .children_count
            .unwrap_or(0),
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
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `LineItem` has no `updated_at` of its own; the clock stands at `now` and the invoice's
    // stamp is a second behind it (`travel(1.second)`).
    let item = LineItem::new().create().on(&tx).await.unwrap();
    let invoice = Invoice::new().create().on(&tx).await.unwrap();
    let item = item
        .change()
        .set(LineItem::invoice_id, invoice.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = now().naive_utc() - chrono::Duration::seconds(1);
    Invoice::filter(Invoice::id.eq(invoice.id))
        .change()
        .set(Invoice::updated_at, before)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let initial = Invoice::find(invoice.id)
        .on(&tx)
        .await
        .unwrap()
        .updated_at
        .unwrap();
    item.touch().on(&tx).await.unwrap();
    let after = Invoice::find(invoice.id)
        .on(&tx)
        .await
        .unwrap()
        .updated_at
        .unwrap();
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
    use loco_orm_conformance::ar::assoc::n1::{Member, MemberSponsor, SponsorSponsorableRecord};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `sponsor.sponsorable` of a sponsor with no target caches nothing; setting the id and the
    // type afterwards (`Member` is `members(:groucho)`) names the target.
    let groucho = Member::find(Id::new(1)).on(&tx).await.unwrap();
    let sponsor = MemberSponsor::new()
        .set(MemberSponsor::sponsorable, groucho.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = MemberSponsor::query()
        .filter(MemberSponsor::id.eq(sponsor.id))
        .includes(MemberSponsor::sponsorable)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let SponsorSponsorableRecord::Member(found) = loaded.sponsorable();
    check("L967", found);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_optional_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `belongs_to :company, optional: true`: the account is valid without one, so it is stored
    // with no key (`firm_id` is an `Option`).
    let account = Account::new()
        .set(Account::credit_limit, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = Account::find(account.id).on(&tx).await.unwrap();
    check("L158", &stored.firm_id.is_none());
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A saved member names its kind. The `.new` half (L1120, a member that is not stored) has no
    // key to name (GAPS `association-writers-memory`).
    let member = Member::new().create().on(&tx).await.unwrap();
    let sponsor = MemberSponsor::new()
        .set(MemberSponsor::sponsorable, member.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = Sponsor::find(Id::new(*sponsor.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1114", &stored.sponsorable_type);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_primary_key_foreign_type_field_updating(
) {
    // `essay.writer = author` over `primary_key: :name` names the author's kind (L1128, and again
    // after the essay is saved, L1134).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new()
        .set(Author::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let essay = AhEssay::new()
        .set(AhEssay::writer, AhEssayWriter::Author(author.name.clone()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = AhEssayRaw::find(Id::new(*essay.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1128", &stored.writer_type);
    check("L1134", &stored.writer_type);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_updates_foreign_id_field_for_new_and_saved_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The saved member's id is the stored id. The `.new` half (L1146, `sponsorable_id` nil for an
    // unsaved member) has no counterpart (GAPS `association-writers-memory`).
    let member = Member::new().create().on(&tx).await.unwrap();
    let sponsor = MemberSponsor::new()
        .set(MemberSponsor::sponsorable, member.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = Sponsor::find(Id::new(*sponsor.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1143", &stored.sponsorable_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_updates_foreign_id_field_for_new_and_saved_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `client.firm = saved_firm` sets `client_of`. The `.new` half (L1158) has no counterpart
    // (GAPS `association-writers-memory`).
    let firm = Company::new()
        .set(Company::name, "Saved")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let client = Client::new()
        .set(Client::client_of, firm.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = Client::find(client.id).on(&tx).await.unwrap();
    check("L1155", &stored.client_of.map(|id| *id.get()));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_primary_key_updates_foreign_id_field_for_new_and_saved_records(
) {
    // `essay.writer_id` is the author's `name`. The `.new` half (L1170, nil for an unsaved author)
    // has no counterpart (GAPS `association-writers-memory`).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new()
        .set(Author::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let essay = AhEssay::new()
        .set(AhEssay::writer, AhEssayWriter::Author(author.name.clone()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = AhEssayRaw::find(Id::new(*essay.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1167", &stored.writer_id);
}
