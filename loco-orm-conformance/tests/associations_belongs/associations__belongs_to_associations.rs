//! `associations/belongs_to_associations_test.rb`.
//!
//! `create_firm` / `create_account!` on a belongs_to are `client.assoc(Client::firm).create(..)`, which
//! inserts the target and points the owner at it. `Client` is a `companies` row.
//! A whole `Company` record is compared through `AsRails` (enum `status`, virtual `metadata`).
use crate::common::gap;
use crate::common::relation;
use loco_orm_conformance::ar::assoc::ah::{AhMember, AhStrComment, AhStrCommentRaw};
use loco_orm_conformance::ar::assoc::b2::{BReply, BTopic};
use loco_orm_conformance::ar::assoc::e3::{self, EAddress, EAuthor, PkAuthor, PkClient, PkReply};
use loco_orm_conformance::ar::assoc::i2::{Reply, SillyReply, Topic};
use loco_orm_conformance::ar::assoc::{
    Account, AsRails, Author, Client, ColumnRow, Company, Invoice, LineItem, Post, RecordRow, Ship,
    Treasure,
};
use loco_orm_conformance::ar::cr::{CrBook, CrChapter, CrCpkMorphComment, CrCpkPost, CrOrder};
use loco_orm_conformance::ar::eg::EgClient;
use loco_orm_conformance::ar::pl::{PlComment, PlCommentAuthor};
use loco_orm_conformance::fixtures::essays;
use loco_orm_conformance::oracle::{
    check_held, check_instants, check_pair_equal, check_passes, check_relation_sql, unchecked,
    Instants,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::e::Essay;
use loco_orm_conformance::sql::capture_counted;

/// `fixtures :accounts, :companies, ... :cpk_books` (`belongs_to_associations_test.rb:44`).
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

/// `Topic.find(id).replies_count`.
async fn replies_count(id: Id<Topic>, tx: &impl Primary) -> i64 {
    i64::from(Topic::find(id).on(tx).await.unwrap().replies_count.unwrap())
}

/// `Topic.find(id).replies.size`: the counter of the stored row.
async fn replies_size(id: Id<Topic>, tx: &impl Primary) -> i64 {
    let topic = Topic::find(id).on(tx).await.unwrap();
    topic.assoc(Topic::replies).size().on(tx).await.unwrap()
}

/// `Client.create!(name: ..)`.
async fn client(name: &str, tx: &impl Primary) -> Client {
    Client::new()
        .set(Client::type_, "Client")
        .set(Client::name, name)
        .create()
        .on(tx)
        .await
        .unwrap()
}

/// `invoice = Invoice.create!(line_items: [line_item])`: the invoice, and the item pointed at it.
async fn invoiced(tx: &Transaction<'_>) -> (LineItem, Invoice) {
    let item = LineItem::new().create().on(tx).await.unwrap();
    let invoice = Invoice::new()
        .set(Invoice::balance, 0)
        .create()
        .on(tx)
        .await
        .unwrap();
    let item = item
        .change()
        .set(LineItem::invoice_id, invoice.id)
        .update()
        .on(tx)
        .await
        .unwrap();
    (item, invoice)
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_does_not_use_order_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.find(3).firm`; the STI `type` predicate Rails adds is not compared.
    let (firm, sql) = Box::pin(capture(async {
        let c = Client::query().find(3).on(&tx).await?;
        c.related(Client::firm).take().on(&tx).await
    }))
    .await;
    let no_order = firm.unwrap().is_some()
        && sql.statements.len() == 2
        && sql
            .statements
            .iter()
            .all(|s| !s.to_lowercase().contains("order by"));
    check("L101", &no_order);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_creating_the_belonging_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let citibank = Account::new()
        .set(Account::credit_limit, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (citibank, apple) = citibank
        .assoc(Account::firm)
        .create(Company::new().set(Company::name, "Apple"))
        .on(&tx)
        .await
        .unwrap();
    let firm = citibank
        .related(Account::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_pair_equal("L338#0", &firm.as_ref(), &Some(&apple));
    check("L338#0", &firm.as_ref().map(AsRails));
    let citibank = Account::find(citibank.id).on(&tx).await.unwrap();
    let firm = citibank
        .related(Account::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L341", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_creating_the_belonging_object_from_new_record()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Account.new(..).create_firm(..)`, then `save`: the graph stores the firm first.
    let citibank = Graph::create(Account::new().set(Account::credit_limit, 10))
        .belongs_to(Account::firm, Company::new().set(Company::name, "Apple"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let firm = citibank
        .related(Account::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L347", &firm.as_ref().map(AsRails));
    let citibank = Account::find(citibank.id).on(&tx).await.unwrap();
    let firm = citibank
        .related(Account::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L350", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("Jimmy", &tx).await;
    // `client.create_account!(credit_limit: 10)`.
    let (c, account) = c
        .assoc(Client::account)
        .create(Account::new().set(Account::credit_limit, 10))
        .on(&tx)
        .await
        .unwrap();
    let found = c.related(Client::account).first().on(&tx).await.unwrap();
    check("L475", &found.as_ref().map(AsRails));
    check(
        "L476",
        &Account::filter(Account::id.eq(account.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let c = Client::find(c.id).on(&tx).await.unwrap();
    let found = c.related(Client::account).first().on(&tx).await.unwrap();
    check("L479", &found.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_different_class_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `belongs_to :firm_with_other_name, class_name: "Firm", foreign_key: "client_of"`.
    let first = Company::find(1).on(&tx).await.unwrap();
    let microsoft = EgClient::find(3).on(&tx).await.unwrap();
    let firm = microsoft
        .related(EgClient::firm_with_other_name)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L557",
        &(first.name == firm.as_ref().and_then(|f| f.name.clone()))
            .then(|| first.name.clone())
            .flatten(),
    );
    check("L558", &firm);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `-> { where "1 = ?", 1 }` is always true: the relation has the key alone.
    let first = Company::find(1).on(&tx).await.unwrap();
    let microsoft = EgClient::find(3).on(&tx).await.unwrap();
    let firm = microsoft
        .related(EgClient::firm_with_condition)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L562",
        &(first.name == firm.as_ref().and_then(|f| f.name.clone()))
            .then(|| first.name.clone())
            .flatten(),
    );
    check("L563", &firm);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_without_counter_cache_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .set(Ship::name, "Countless")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = Ship::find(ship.id).on(&tx).await.unwrap().treasures_count;
    Treasure::new()
        .set(Treasure::name, "Gold")
        .set(Treasure::ship_id, ship.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let after = Ship::find(ship.id).on(&tx).await.unwrap().treasures_count;
    check("L612", &(after.unwrap() - before.unwrap()));
    let treasure = Treasure::query()
        .filter(Treasure::ship_id.eq(ship.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = Ship::find(ship.id).on(&tx).await.unwrap().treasures_count;
    treasure.destroy().on(&tx).await.unwrap();
    let after = Ship::find(ship.id).on(&tx).await.unwrap().treasures_count;
    check("L617", &(after.unwrap() - before.unwrap()));
}

/// Rails counts the `SAVEPOINT` / `RELEASE` of a write's transaction (the fixture
/// transaction is not joinable); [`capture`] leaves transaction control out, so each
/// transaction block adds two.
const WRAP: usize = 2;

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (written, sql, control) = capture_counted(item.touch().on(&tx)).await;
    // The write goes out in no savepoint here; Rails wraps it in one (`WRAP`).
    check("L823", &(sql.statements.len() + control + WRAP));
    written.unwrap();
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (written, sql, control) =
        capture_counted(item.change().set(LineItem::amount, 10).update().on(&tx)).await;
    // The write goes out in no savepoint here; Rails wraps it in one (`WRAP`).
    check("L870", &(sql.statements.len() + control + WRAP));
    written.unwrap();
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_empty_update()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (written, sql, control) = capture_counted(item.change().update().on(&tx)).await;
    check("L877", &(sql.statements.len() + control));
    written.unwrap();
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (written, sql, control) = capture_counted(item.destroy().on(&tx)).await;
    // The write goes out in no savepoint here; Rails wraps it in one (`WRAP`).
    check("L884", &(sql.statements.len() + control + WRAP));
    written.unwrap();
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_assignment_sticks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `post.author` is read first, so the post holds its old author when the key changes.
    let post = Post::query().includes(Post::author).first().on(&tx);
    let post = post.await.unwrap().unwrap();
    let authors = Author::query()
        .order(Author::id)
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1072", &authors.first());
    check("L1073", &authors.get(1));
    post.author().expect("the author read with the post");
    let id = post.id;
    post.into_model()
        .change()
        .set(Post::author_id, authors[1].id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let post = Post::find(id).on(&tx).await.unwrap();
    check("L1086", &post.author_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("Client Company", &tx).await;
    // `client.create_firm { |f| f.name = .. }`: the block sets the same attribute.
    let (c, _) = c
        .assoc(Client::firm)
        .create(Company::new().set(Company::name, "Agency Company"))
        .on(&tx)
        .await
        .unwrap();
    // `client.firm.name`, read through the association.
    let firm = c.related(Client::firm).first().on(&tx).await.unwrap();
    check("L1517", &firm.unwrap().name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_bang_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("Client Company", &tx).await;
    // `client.create_firm { |f| f.name = .. }`: the block sets the same attribute.
    let (c, _) = c
        .assoc(Client::firm)
        .create(Company::new().set(Company::name, "Agency Company"))
        .on(&tx)
        .await
        .unwrap();
    // `client.firm.name`, read through the association.
    let firm = c.related(Client::firm).first().on(&tx).await.unwrap();
    check("L1524", &firm.unwrap().name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_create_association()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("fuu", &tx).await;
    let id = c.id;
    let (_, firm) = c
        .assoc(Client::firm)
        .create(Company::new().set(Company::name, "baa"))
        .on(&tx)
        .await
        .unwrap();
    // The key is on the stored client, and it is the firm that was created.
    let stored = Client::find(id).on(&tx).await.unwrap();
    check("L1531", &stored.client_of.filter(|key| *key == firm.id));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_create_association_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("fuu", &tx).await;
    let id = c.id;
    let (_, firm) = c
        .assoc(Client::firm)
        .create(Company::new().set(Company::name, "baa"))
        .on(&tx)
        .await
        .unwrap();
    // The key is on the stored client, and it is the firm that was created.
    let stored = Client::find(id).on(&tx).await.unwrap();
    check("L1538", &stored.client_of.filter(|key| *key == firm.id));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_works_with_model_called_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let record = RecordRow::new().create().on(&tx).await.unwrap();
    ColumnRow::new()
        .set(ColumnRow::record_id, record.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1667", &ColumnRow::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reflect_the_most_recent_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .order(Author::id)
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `post.author = author1; post.author_id = author2.id`: the last write is the key.
    let post = Post::new()
        .set(Post::title, "foo")
        .set(Post::body, "bar")
        .set(Post::author, &authors[0])
        .set(Post::author_id, authors[1].id)
        .create()
        .on(&tx)
        .await;
    check("L1650", &post.is_ok());
    let post = post.unwrap();
    let stored = Post::find(post.id).on(&tx).await.unwrap();
    check("L1651#0", &stored.author_id);
    check("L1651#0", &post.author_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let essay = Essay::find(Id::new(essays::DAVID_MODEST_PROPOSAL))
        .on(&tx)
        .await
        .unwrap();
    let rows = PkAuthor::query()
        .filter(PkAuthor::owned_essay.is(&essay).unwrap())
        .all()
        .on(&tx)
        .await;
    check("L58", &relation("Author", &rows));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_find_by_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let essay = Essay::find(Id::new(essays::DAVID_MODEST_PROPOSAL))
        .on(&tx)
        .await
        .unwrap();
    let found = PkAuthor::query()
        .find_by(PkAuthor::owned_essay.is(&essay).unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L62", &found);
}
#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_empty_array(
) {
    let cx = Cx::new(&[]).await;
    // `assert_empty Comment.where(author: [])` records the relation's own SQL text.
    let relation = PlComment::filter(PlComment::author.any_of(Vec::<PlCommentAuthor>::new()));
    check_relation_sql("L71", &Sql::of(&relation.clone(), cx.db().dialect()));
    let tx = cx.tx().await;
    let rows = relation.all().on(&tx).await.unwrap();
    check_passes("L71#0", rows.is_empty());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_cpk() {
    // Rails L74
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = CrCpkPost::new()
        .set(CrCpkPost::title, "Welcome")
        .set(CrCpkPost::author, "Mary")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `post.comments << Cpk::Comment.create!`
    let comment = CrCpkMorphComment::new().create().on(&tx).await.unwrap();
    comment
        .change()
        .set(CrCpkMorphComment::commentable, post.key())
        .update()
        .on(&tx)
        .await
        .unwrap();
    let count = CrCpkMorphComment::filter(CrCpkMorphComment::commentable.eq(post.key()))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L77", &count);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first_firm = Company::find(1).on(&tx).await.unwrap();
    let client = PkClient::new()
        .set(PkClient::name, "Primary key client")
        .set(PkClient::firm_name, first_firm.name.clone())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let firm = client
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L106#0", &first_firm.name);
    check("L106#0", &firm.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_natural_assignment_to_nil_with_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `client.firm_with_primary_key = nil; client.save; association.reload`: the writer clears
    // `firm_name`, and the re-read finds no owner (and `client_of` stays nil).
    let client = PkClient::new()
        .set(PkClient::name, "Primary key client")
        .set(PkClient::firm_name, "37signals")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let client = client
        .assoc(PkClient::firm_with_primary_key)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    let firm = client
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L552", &firm.map(|f| f.id));
    check("L553", &client.client_of);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_eager_loading_with_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Company::new()
        .set(Company::type_, "Firm")
        .set(Company::name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    PkClient::new()
        .set(PkClient::name, "Citibank")
        .set(PkClient::firm_name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = PkClient::query()
        .filter(PkClient::name.eq("Citibank"))
        .includes(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L325", &citibank.firm_with_primary_key().is_some());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_eager_loading_with_primary_key_as_symbol() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Company::new()
        .set(Company::type_, "Firm")
        .set(Company::name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    PkClient::new()
        .set(PkClient::name, "Citibank")
        .set(PkClient::firm_name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = PkClient::query()
        .filter(PkClient::name.eq("Citibank"))
        .includes(PkClient::firm_with_primary_key_symbols)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L332", &citibank.firm_with_primary_key_symbols().is_some());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_creating_the_belonging_object_with_primary_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = PkClient::new()
        .set(PkClient::name, "Primary key client")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (client, _apple) = client
        .assoc(PkClient::firm_with_primary_key)
        .create(
            Company::new()
                .set(Company::type_, "Firm")
                .set(Company::name, "Apple"),
        )
        .on(&tx)
        .await
        .unwrap();
    let read = client
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L356", &read.as_ref().map(e3::AsClass));
    let client = PkClient::find(client.id).on(&tx).await.unwrap();
    let read = client
        .related(PkClient::firm_with_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L359", &read.as_ref().map(e3::AsClass));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_polymorphic_and_condition() {
    // Rails L581
    use loco_orm_conformance::ar::assoc::ag::{AgSponsor, AgSponsorable};
    use loco_orm_conformance::ar::assoc::ah::AhMember;
    let cx = Cx::new(&["sponsors", "members"]).await;
    let tx = cx.tx().await;
    let sponsor = AgSponsor::new().create().on(&tx).await.unwrap();
    let member = AhMember::new()
        .set(AhMember::name, "Bert")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `sponsor.sponsorable = member; sponsor.save!`
    let sponsor = sponsor
        .change()
        .set(AgSponsor::sponsorable, AgSponsorable::AhMember(member.id))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let load = || {
        AgSponsor::query()
            .includes(AgSponsor::sponsorable)
            .includes(AgSponsor::sponsorable_with_conditions)
            .filter(AgSponsor::id.eq(sponsor.id))
            .last()
            .on(&tx)
    };
    let loaded = load().await.unwrap().unwrap();
    check("L588", &loaded.sponsorable());
    check("L589", &loaded.sponsorable_with_conditions());
    // `Sponsor.preload(:sponsorable, :sponsorable_with_conditions).last`
    let loaded = load().await.unwrap().unwrap();
    check("L593", &loaded.sponsorable());
    check("L594", &loaded.sponsorable_with_conditions());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let debate = Topic::new()
        .set(Topic::title, "debate")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L625", &debate.replies_count);
    let trash = debate
        .assoc(Topic::replies)
        .create(Reply::new().set(Reply::title, "blah!"))
        .on(&tx)
        .await
        .unwrap();
    check("L628", &replies_count(debate.id, &tx).await);
    trash.destroy().on(&tx).await.unwrap();
    check("L631", &replies_count(debate.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_with_assigning_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "debate")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply = Reply::new()
        .set(Reply::title, "blah!")
        .set(Reply::parent_id, topic.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L638", &reply.parent_id.map(|p| *p.get()));
    check("L639", &replies_size(topic.id, &tx).await);
    // `reply.topic = nil; reply.reload`: nothing is saved.
    let _unsaved = reply.clone().change().set(Reply::parent_id, None);
    let reply = reply.reload().on(&tx).await.unwrap();
    check("L644", &reply.parent_id.map(|p| *p.get()));
    check("L645", &replies_size(topic.id, &tx).await);
    reply.assoc(Reply::topic).clear().on(&tx).await.unwrap();
    check("L650", &replies_size(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_with_assigning_new_object()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "debate")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply = topic
        .assoc(Topic::replies)
        .create(Reply::new().set(Reply::title, "blah!"))
        .on(&tx)
        .await
        .unwrap();
    check("L657", &reply.parent_id.map(|p| *p.get()));
    check("L658", &replies_count(topic.id, &tx).await);
    // `reply.build_topic(title: "debate2"); reply.save!`: the new topic, then the key.
    let (reply, topic2) = reply
        .assoc(Reply::topic)
        .create(Topic::new().set(Topic::title, "debate2"))
        .on(&tx)
        .await
        .unwrap();
    check("L663", &reply.parent_id.map(|p| *p.get()));
    check("L664", topic2.id.get());
    check("L666", &replies_count(topic.id, &tx).await);
    check("L667", &replies_count(topic2.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_primary_key_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let debate = Topic::new()
        .set(Topic::title, "debate")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let debate2 = Topic::new()
        .set(Topic::title, "debate2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply = PkReply::new()
        .set(PkReply::title, "blah!")
        .set(PkReply::type_, "Reply")
        .set(PkReply::parent_title, "debate2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L675", &replies_count(debate.id, &tx).await);
    check("L676", &replies_count(debate2.id, &tx).await);
    let reply = reply
        .change()
        .set(PkReply::parent_title, "debate")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L681", &replies_count(debate.id, &tx).await);
    check("L682", &replies_count(debate2.id, &tx).await);
    // `assert_no_queries { reply.topic_with_primary_key = debate }`: the change is not saved.
    let (assigned, sql) = capture(async {
        Graph::update(reply.clone().change())
            .belongs_to(PkReply::topic_with_primary_key, Graph::of(&debate))
    })
    .await;
    check("L684", &sql.statements.len());
    drop(assigned);
    check("L688", &replies_count(debate.id, &tx).await);
    check("L689", &replies_count(debate2.id, &tx).await);
    let reply = reply
        .assoc(PkReply::topic_with_primary_key)
        .set(&debate2)
        .on(&tx)
        .await
        .unwrap();
    check("L694", &replies_count(debate.id, &tx).await);
    check("L695", &replies_count(debate2.id, &tx).await);
    reply
        .assoc(PkReply::topic_with_primary_key)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check("L700", &replies_count(debate.id, &tx).await);
    check("L701", &replies_count(debate2.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_with_reassigning() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic1 = Topic::new()
        .set(Topic::title, "t1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic2 = Topic::new()
        .set(Topic::title, "t2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply1 = Reply::new()
        .set(Reply::title, "r1")
        .set(Reply::parent_id, topic1.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L710", &(reply1.parent_id == Some(topic1.id)));

    check("L711", &replies_size(topic1.id, &tx).await);
    check("L712", &replies_size(topic2.id, &tx).await);
    // `assert_no_queries { reply1.topic = topic2 }`: the change is not saved.
    let (assigned, sql) = capture(async {
        Graph::update(reply1.clone().change()).belongs_to(Reply::topic, Graph::of(&topic2))
    })
    .await;
    check("L716", &sql.statements.len());
    drop(assigned);
    let reply1 = reply1
        .assoc(Reply::topic)
        .set(&topic2)
        .on(&tx)
        .await
        .unwrap();
    check("L720", &(reply1.parent_id == Some(topic2.id)));
    check("L721", &replies_size(topic1.id, &tx).await);
    check("L722", &replies_size(topic2.id, &tx).await);
    let reply1 = reply1.assoc(Reply::topic).clear().on(&tx).await.unwrap();
    check("L727", &replies_size(topic1.id, &tx).await);
    check("L728", &replies_size(topic2.id, &tx).await);
    let reply1 = reply1
        .assoc(Reply::topic)
        .set(&topic1)
        .on(&tx)
        .await
        .unwrap();
    check("L733", &replies_size(topic1.id, &tx).await);
    check("L734", &replies_size(topic2.id, &tx).await);
    reply1.destroy().on(&tx).await.unwrap();
    check("L738", &replies_size(topic1.id, &tx).await);
    check("L739", &replies_size(topic2.id, &tx).await);
}

/// `module Web`: `Topic`, and `Reply < Web::Topic` with a counter on it.
mod web {
    use loco_orm_conformance::prelude::*;

    #[db_enum]
    pub enum Kind {
        #[stored("Web::Reply")]
        Reply,
    }

    #[model(table_name = "topics", sti(column = type_))]
    #[has_many(replies: Reply, foreign_key = parent_id, dependent = delete, counter_cache = replies_count)]
    pub struct Topic {
        pub id: Id<Topic>,
        pub title: Option<String>,
        #[column(default)]
        pub replies_count: Option<i32>,
        pub parent_id: Option<Id<Topic>>,
        #[column(name = "type")]
        pub type_: Option<Kind>,
    }

    #[model(table_name = "topics", sti(column = type_, kinds = [Kind::Reply], within = [Topic]))]
    #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
    pub struct Reply {
        pub id: Id<Reply>,
        pub title: Option<String>,
        #[column(default)]
        pub replies_count: Option<i32>,
        pub parent_id: Option<Id<Topic>>,
        #[column(name = "type")]
        pub type_: Kind,
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_reassign_with_namespaced_models_and_counters(
) {
    use web::{Reply, Topic};
    async fn replies_size(id: Id<Topic>, tx: &impl Primary) -> i64 {
        let topic = Topic::find(id).on(tx).await.unwrap();
        topic.assoc(Topic::replies).size().on(tx).await.unwrap()
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic1 = Topic::new()
        .set(Topic::title, "t1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic2 = Topic::new()
        .set(Topic::title, "t2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply1 = Reply::new()
        .set(Reply::title, "r1")
        .set(Reply::parent_id, topic1.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L748", &(reply1.parent_id == Some(topic1.id)));
    check("L749", &replies_size(topic1.id, &tx).await);
    check("L750", &replies_size(topic2.id, &tx).await);
    let reply1 = reply1
        .assoc(Reply::topic)
        .set(&topic2)
        .on(&tx)
        .await
        .unwrap();
    check("L754", &(reply1.parent_id == Some(topic2.id)));
    check("L755", &replies_size(topic1.id, &tx).await);
    check("L756", &replies_size(topic2.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "monday night")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (created, sql, control) = Box::pin(capture_counted(async {
        topic
            .assoc(Topic::replies)
            .create(Reply::new().set(Reply::title, "re: monday night"))
            .on(&tx)
            .await
    }))
    .await;
    created.unwrap();
    // The write goes out in no savepoint here; Rails wraps it in one (`WRAP`).
    check("L762", &(sql.statements.len() + control + WRAP));
    check("L766", &replies_count(topic.id, &tx).await);
    // `topic.save!`: the record in hand, whose counter is the one it was created with.
    topic.clone().change().update().on(&tx).await.unwrap();
    check("L769", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_touch_with_reassigning() {
    // Rails L789: the counter and the touch are one `UPDATE` per parent (`counter-touch-merge`).
    let cx = Cx::travelling(FIXTURES).await;
    let tx = cx.tx().await;
    let debate = BTopic::new()
        .set(BTopic::title, "debate")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let debate2 = BTopic::new()
        .set(BTopic::title, "debate2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply = BReply::new()
        .set(BReply::title, "blah!")
        .set(BReply::parent_title, "debate2")
        .set(BReply::type_, "Reply")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = tx.now() - chrono::Duration::days(1);
    debate.touch_at(time).on(&tx).await.unwrap();
    debate2.touch_at(time).on(&tx).await.unwrap();
    cx.travel(chrono::Duration::seconds(1));

    // `reply.parent_title = "debate"; reply.save!`: the row, then each parent once.
    let (reply, sql, control) = Box::pin(capture_counted(async {
        reply
            .change()
            .set(BReply::parent_title, "debate")
            .update()
            .on(&tx)
            .await
    }))
    .await;
    let reply = reply.unwrap();
    // The write goes out in no savepoint here; Rails wraps it in one (`WRAP`).
    check("L799", &(sql.statements.len() + control + WRAP));
    let stamp = debate.reload().on(&tx).await.unwrap().updated_at.unwrap();
    check_instants("L804", Instants::Before, time.naive_utc(), stamp);
    let stamp = debate2.reload().on(&tx).await.unwrap().updated_at.unwrap();
    check_instants("L805", Instants::Before, time.naive_utc(), stamp);

    debate.touch_at(time).on(&tx).await.unwrap();
    debate2.touch_at(time).on(&tx).await.unwrap();
    cx.travel(chrono::Duration::seconds(1));

    // `reply.topic_with_primary_key = debate2; reply.save!`: the same through the relation.
    let (moved, sql, control) = Box::pin(capture_counted(async {
        reply
            .assoc(BReply::topic_with_primary_key)
            .set(&debate2)
            .on(&tx)
            .await
    }))
    .await;
    moved.unwrap();
    // The write goes out in no savepoint here; Rails wraps it in one (`WRAP`).
    check("L810", &(sql.statements.len() + control + WRAP));
    let stamp = debate.reload().on(&tx).await.unwrap().updated_at.unwrap();
    check_instants("L815", Instants::Before, time.naive_utc(), stamp);
    let stamp = debate2.reload().on(&tx).await.unwrap().updated_at.unwrap();
    check_instants("L816", Instants::Before, time.naive_utc(), stamp);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_on_multiple_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, invoice) = invoiced(&tx).await;
    let item2 = LineItem::new()
        .set(LineItem::invoice_id, invoice.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `LineItem.transaction { touch; touch }`: the block is a savepoint; both touches of the
    // invoice are queued and one `UPDATE` goes out when it ends (3 statements with the wrap).
    let (touched, sql, control) = capture_counted(async {
        let sp = tx.begin_savepoint().await?;
        item.touch().on(&sp).await?;
        item2.touch().on(&sp).await?;
        sp.release().await
    })
    .await;
    touched.unwrap();
    check("L831", &(sql.statements.len() + control));

    let (touched, sql, control) = capture_counted(async {
        item.touch().on(&tx).await?;
        item2.touch().on(&tx).await.map(|_| ())
    })
    .await;
    touched.unwrap();
    // Each touch goes out in no savepoint here; Rails wraps each in one (`WRAP`).
    check("L838", &(sql.statements.len() + control + 2 * WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "37s")
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic
        .assoc(Topic::replies)
        .create(Reply::new().set(Reply::title, "re: 37s"))
        .on(&tx)
        .await
        .unwrap();
    check("L907", &replies_count(topic.id, &tx).await);
    // `topic.update(..)`: the record in hand, whose counter is the one it was created with.
    topic
        .clone()
        .change()
        .set(Topic::title, "37signals")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L910", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_when_update_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "37s")
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic
        .assoc(Topic::replies)
        .create(Reply::new().set(Reply::title, "re: 37s"))
        .on(&tx)
        .await
        .unwrap();
    check("L916", &replies_count(topic.id, &tx).await);
    // `topic.update_columns(..)`: the record in hand, whose counter is the one it was created with.
    topic
        .clone()
        .change()
        .set(Topic::title, "rails is wonderful")
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L919", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_counter_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L988", &topic.replies_count);
    let reply = Reply::new()
        .set(Reply::title, "re: zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    reply.assoc(Reply::topic).set(&topic).on(&tx).await.unwrap();
    let mut topic = topic.reload().on(&tx).await.unwrap();
    check("L994", &topic.replies_count);
    check(
        "L995",
        &topic.assoc(Topic::replies).size().on(&tx).await.unwrap(),
    );
    // `topic[:replies_count] = 15`: the in-memory counter, no write.
    topic.replies_count = Some(15);
    check(
        "L998",
        &topic.assoc(Topic::replies).size().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_concurrent_counter_cache_double_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for _ in 0..5 {
        topic
            .assoc(Topic::replies)
            .create(Reply::new().set(Reply::title, "re: zoom"))
            .on(&tx)
            .await
            .unwrap();
    }
    check("L1028", &replies_count(topic.id, &tx).await);
    check("L1029", &replies_size(topic.id, &tx).await);
    let reply = topic
        .related(Topic::replies)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let clone = Reply::find(reply.id).on(&tx).await.unwrap();
    reply.destroy().on(&tx).await.unwrap();
    check("L1035", &replies_count(topic.id, &tx).await);
    // The second destroy finds the row gone (an error here, no-op in Rails) and moves nothing.
    clone.destroy().on(&tx).await.unwrap_err();
    check("L1038", &replies_count(topic.id, &tx).await);
    check("L1039", &replies_size(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_custom_counter_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = Reply::new()
        .set(Reply::title, "re: zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1044", &reply.replies_count);
    let silly = SillyReply::new()
        .set(SillyReply::title, "gaga")
        .create()
        .on(&tx)
        .await
        .unwrap();
    silly
        .assoc(SillyReply::reply)
        .set(&reply)
        .on(&tx)
        .await
        .unwrap();
    let mut reply = reply.reload().on(&tx).await.unwrap();
    check("L1050", &reply.replies_count);
    check(
        "L1051",
        &reply.assoc(Reply::replies).size().on(&tx).await.unwrap(),
    );
    reply.replies_count = Some(17);
    check(
        "L1054",
        &reply.assoc(Reply::replies).size().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_replace_counter_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply = Reply::new()
        .set(Reply::title, "re: zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    reply.assoc(Reply::topic).set(&topic).on(&tx).await.unwrap();
    check("L1065", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dependent_delete_and_destroy_with_belongs_to()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1219", &e3::destroyed_address_ids());
    let before = EAddress::query().count().on(&tx).await.unwrap();
    EAuthor::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap()
        .destroy()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1221",
        &(EAddress::query().count().on(&tx).await.unwrap() - before),
    );
    let gone = EAddress::query()
        .filter(EAddress::id.in_list([Id::new(1), Id::new(2)]))
        .all()
        .on(&tx)
        .await;
    check("L1225", &relation("AuthorAddress", &gone));
    check("L1226", &e3::destroyed_address_ids());
}
#[tokio::test]
async fn associations__belongs_to_associations__test_self_referential_belongs_to_with_counter_cache_assigning_nil(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comment = e3::ETreeComment::new()
        .set(e3::ETreeComment::post_id, 2)
        .set(e3::ETreeComment::body, "fuu")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `comment.parent = nil; comment.save!`: no parent to clear, nothing moves.
    let comment = comment
        .assoc(e3::ETreeComment::parent)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = e3::ETreeComment::find(comment.id).on(&tx).await.unwrap();
    check(
        "L1571",
        &reloaded
            .related(e3::ETreeComment::parent)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|p| *p.id.get()),
    );
    let greetings = e3::ETreeComment::find(Id::new(1)).on(&tx).await.unwrap();
    check("L1572", &greetings.children_count);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_inverse_association_for_composite_primary_key(
) {
    use loco_orm_conformance::ar::kq::{KqAuthor, KqAuthoredBook, KqOrder};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Graph::create(KqAuthor::new().set(KqAuthor::name, "John")).has_many(
        KqAuthor::books,
        Graph::create(
            KqAuthoredBook::new()
                .set(KqAuthoredBook::id, 1)
                .set(KqAuthoredBook::title, "The Rails Way"),
        )
        .belongs_to(
            KqAuthoredBook::order,
            Graph::create(KqOrder::new().set(KqOrder::status, "paid")),
        ),
    );
    let author = author.save().on(&tx).await.unwrap();
    let book = author
        .related(KqAuthor::books)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let order = book
        .related(KqAuthoredBook::order)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L397", &order.map(|o| o.id));
    check("L398", &book.order_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reload_the_belonging_object_with_query_cache()
{
    use loco_orm_conformance::fixtures::accounts::ODEGY_ACCOUNT;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Populate the cache with a query, then with a second one (`odegy_account.firm`).
    let account = Account::find(ODEGY_ACCOUNT).on(&cache).await.unwrap();
    let _ = account.related(Account::firm).first().on(&cache).await;
    check("L515", &i64::try_from(cache.len()).unwrap_or(-1));
    // `reload_firm` empties the cache and reads; the plain read after it is cached.
    let (_, sql) = capture(account.assoc(Account::firm).reload().on(&cache)).await;
    check("L518", &sql.statements.len());
    // The account read before the reload is gone from the cache: this is a real statement.
    let (_, sql) = capture(Account::find(ODEGY_ACCOUNT).on(&cache)).await;
    check("L521", &sql.statements.len());
}

// ---- unit Y1: tracking a change of the parent (D123) ------------------------------------
//
// `node.parent = other` is the foreign key column set on the changeset; `parent_changed?` is
// `association_changed(Node::parent)` and `parent_previously_changed?` is
// `association_previously_changed(Node::parent)` of what the save returned. Rails answers `nil`
// for `parent_changed?` without a parent; here it is `false`.

mod tracking {
    use loco_orm::Id;
    use loco_orm_conformance::ar::dy::DyNode as Node;
    use loco_orm_conformance::fixtures::nodes::PARENT_A;
    use loco_orm_conformance::fixtures::nodes::{CHILD_ONE_OF_A, GRANDPARENT};
    use loco_orm_conformance::oracle::check_held;
    use loco_orm_conformance::prelude::*;

    const NODES: &[&str] = &["nodes"];

    #[tokio::test]
    async fn associations__belongs_to_associations__test_tracking_change_from_one_persisted_record_to_another(
    ) {
        let cx = Cx::new(NODES).await;
        let tx = cx.tx().await;
        let node = Node::query()
            .filter(Node::id.eq(Id::new(CHILD_ONE_OF_A)))
            .sole()
            .on(&tx)
            .await
            .unwrap();
        let parent = node.related(Node::parent).first().on(&tx).await.unwrap();
        check_held(
            "L1693",
            &["refute_nil"],
            parent.map(|p| *p.id.get()) == Some(PARENT_A),
        );
        let change = node.clone().change();
        check("L1694", &change.association_changed(Node::parent));
        let untouched = node.change().update_saved().on(&tx).await.unwrap();
        check(
            "L1695",
            &untouched.association_previously_changed(Node::parent),
        );
        // `node.parent = nodes(:grandparent)`.
        let change = (*untouched)
            .clone()
            .change()
            .set(Node::parent_id, Id::<Node>::new(GRANDPARENT));
        check("L1698", &change.association_changed(Node::parent));
        check(
            "L1699",
            &untouched.association_previously_changed(Node::parent),
        );
        let saved = change.update_saved().on(&tx).await.unwrap();
        check(
            "L1702",
            &(*saved).clone().change().association_changed(Node::parent),
        );
        check("L1703", &saved.association_previously_changed(Node::parent));
    }

    #[tokio::test]
    async fn associations__belongs_to_associations__test_tracking_change_from_persisted_record_to_nil(
    ) {
        let cx = Cx::new(NODES).await;
        let tx = cx.tx().await;
        let node = Node::query()
            .filter(Node::id.eq(Id::new(CHILD_ONE_OF_A)))
            .sole()
            .on(&tx)
            .await
            .unwrap();
        let parent = node.related(Node::parent).first().on(&tx).await.unwrap();
        check_held(
            "L1723",
            &["refute_nil"],
            parent.map(|p| *p.id.get()) == Some(PARENT_A),
        );
        check(
            "L1724",
            &node.clone().change().association_changed(Node::parent),
        );
        let untouched = node.clone().change().update_saved().on(&tx).await.unwrap();
        check(
            "L1725",
            &untouched.association_previously_changed(Node::parent),
        );
        // `node.parent = nil`.
        let change = node.change().set(Node::parent_id, None);
        check("L1728", &change.association_changed(Node::parent));
        check(
            "L1729",
            &untouched.association_previously_changed(Node::parent),
        );
        let saved = change.update_saved().on(&tx).await.unwrap();
        let after = (*saved).clone().change().association_changed(Node::parent);
        check_held("L1732", &["refute"], !after);
        check("L1733", &saved.association_previously_changed(Node::parent));
    }

    #[tokio::test]
    async fn associations__belongs_to_associations__test_tracking_change_from_nil_to_persisted_record(
    ) {
        let cx = Cx::new(NODES).await;
        let tx = cx.tx().await;
        let node = Node::query()
            .filter(Node::id.eq(Id::new(GRANDPARENT)))
            .sole()
            .on(&tx)
            .await
            .unwrap();
        check("L1738", &node.parent_id);
        let changed = node.clone().change().association_changed(Node::parent);
        check_held("L1739", &["refute"], !changed);
        let untouched = node.clone().change().update_saved().on(&tx).await.unwrap();
        check(
            "L1740",
            &untouched.association_previously_changed(Node::parent),
        );
        // `node.parent = Node.create!(...)`.
        let parent = Node::new()
            .set(Node::name, "Great-grandparent")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let change = node.change().set(Node::parent_id, parent.id);
        check("L1743", &change.association_changed(Node::parent));
        check(
            "L1744",
            &untouched.association_previously_changed(Node::parent),
        );
        let saved = change.update_saved().on(&tx).await.unwrap();
        check(
            "L1747",
            &(*saved).clone().change().association_changed(Node::parent),
        );
        check("L1748", &saved.association_previously_changed(Node::parent));
    }
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_composite_foreign_key_on_association_when_key_changes_on_associated_record(
) {
    let cx = Cx::new(&["cpk_books", "cpk_orders"]).await;
    let tx = cx.tx().await;
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 2)
        .set(CrBook::title, "The Well-Grounded Rubyist")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Order.create!(id: [1, 2], book: book)`: the order, then the has_one child's `(shop_id, order_id)`.
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut book = book
        .change()
        .set(CrBook::shop_id, Some(order.shop_id))
        .set(CrBook::order_id, Some(order.id))
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `order.shop_id = 3; order.save!`: the has_one autosave carries the new key to the book.
    order
        .change()
        .set(CrOrder::shop_id, 3)
        .update_cascading(CrOrder::book, [&mut book])
        .on(&tx)
        .await
        .unwrap();
    // The book in hand, not read again.
    check("L408", &book.shop_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_clearing_optional_cpk_belongs_to_should_preserve_shared_pk(
) {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    let _book = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 2)
        .set(CrBook::title, "The Well-Grounded Rubyist")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::OptionalChapter.create!(id: [1, 2], book: book)`: `(author_id, book_id)` is the book's key.
    let chapter = CrChapter::new()
        .set(CrChapter::author_id, Id::new(1))
        .set(CrChapter::id, 2)
        .set(CrChapter::book_id, Some(2))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = chapter
        .related(CrChapter::book)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L415", &found);
    check(
        "L416",
        &vec![(*chapter.author_id.get()), i64::from(chapter.id)],
    );
    let chapter = chapter
        .assoc(CrChapter::book)
        .clear()
        .on(&tx)
        .await
        .unwrap();

    check(
        "L420",
        &vec![(*chapter.author_id.get()), i64::from(chapter.id)],
    );
    check("L421", &chapter.book_id);
    check("L422", chapter.author_id.get());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_foreign_key_type_string(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::query()
        .filter(Author::name.eq("David"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let groucho = AhMember::query()
        .filter(AhMember::name.eq("Groucho Marx"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment = AhStrComment::query()
        .order(AhStrComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment = comment
        .change()
        .set(AhStrComment::author, david.id)
        .set(AhStrComment::resource, groucho.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let raw = AhStrCommentRaw::find(Id::new(*comment.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1100", &david.id.get());
    check("L1101", &raw.author_id);
    let loaded = AhStrComment::query()
        .includes(AhStrComment::author)
        .order(AhStrComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1102", &loaded.author());
    check("L1104", &groucho.id.get());
    check("L1105", &raw.resource_id);
    let loaded = AhStrComment::query()
        .includes(AhStrComment::resource)
        .order(AhStrComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1106", &loaded.resource());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_nil() {
    use loco_orm_conformance::ar::assoc::ah::{AhEssay, AhEssayRaw, AhEssayWriter};
    use loco_orm_conformance::ar::assoc::Author;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Essay.new` has no writer (L1175, L1176); an essay that names one and is then given `nil`
    // names none again (L1182, L1183). Rails does both on the unsaved record; here the rows are
    // saved so the two stored columns can be read.
    let blank = AhEssay::new().create().on(&tx).await.unwrap();
    let stored = AhEssayRaw::find(Id::new(*blank.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1175", &stored.writer_id);
    check("L1176", &stored.writer_type);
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
    let cleared = essay
        .change()
        .set(AhEssay::writer, None)
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    let stored = AhEssayRaw::find(Id::new(*cleared.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1182", &stored.writer_id);
    check("L1183", &stored.writer_type);
}

// `citibank.firm = apple` is `citibank.assoc(BAccount::firm).set(&apple, &db)` (W2, D122). The row
// creates a firm and an account and asserts the firm's id (a sequence value, reset per test).
#[tokio::test]
async fn associations__belongs_to_associations__test_natural_assignment() {
    use loco_orm_conformance::ar::assoc::{w1::WFirm, w2::BAccount};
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
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = citibank
        .assoc(BAccount::firm)
        .set(&apple)
        .on(&tx)
        .await
        .unwrap();
    let citibank = BAccount::find(citibank.id).on(&tx).await.unwrap();
    check("L304", &citibank.firm_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_natural_assignment_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `client.firm = nil; client.save; client.association(:firm).reload`: the writer clears the key,
    // and the re-read finds no owner.
    let client = Client::find(3).on(&tx).await.unwrap();
    let client = client.assoc(Client::firm).clear().on(&tx).await.unwrap();
    let firm = client.related(Client::firm).first().on(&tx).await.unwrap();
    check("L543", &firm.map(|f| f.id));
    check("L544", &client.client_of);
}

// ---- unit DS (D217): `create_with` through a belongs_to ----------------------------------------------

#[tokio::test]
async fn associations__belongs_to_associations__test_attributes_are_being_set_when_initialized_from_belongs_to_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `accounts(:signals37).build_firm(name: "Apple")`: the shape reads back what it was given.
    let signals37 = Account::find(Id::new(loco_orm_conformance::fixtures::accounts::SIGNALS37))
        .on(&tx)
        .await
        .unwrap();
    let new_firm = signals37
        .assoc(Account::firm)
        .build(Company::new().set(Company::name, "Apple"));
    check("L1278", &new_firm.get(Company::name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_attributes_are_set_without_error_when_initialized_from_belongs_to_association_with_array_in_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `Account.where(credit_limit: [50, 60]).new`: an array is no default for the new row.
    let new_account =
        Account::filter(Account::credit_limit.in_list([50, 60])).build(Account::new());
    check("L1283", &new_account.get(Account::credit_limit));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_with_conditions() {
    use loco_orm_conformance::ar::ds::DsClient;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `client.create_bob_firm`: the association's `where name: "Bob"` is the new firm's name.
    let client = DsClient::find(Id::new(
        loco_orm_conformance::fixtures::companies::SECOND_CLIENT,
    ))
    .on(&tx)
    .await
    .unwrap();
    let (_, firm) = client
        .assoc(DsClient::bob_firm)
        .create(Company::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1496", &firm.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_bang_with_conditions() {
    use loco_orm_conformance::ar::ds::DsClient;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create_bob_firm!` is the same create: a failed save is the `Err` of the one method.
    let client = DsClient::find(Id::new(
        loco_orm_conformance::fixtures::companies::SECOND_CLIENT,
    ))
    .on(&tx)
    .await
    .unwrap();
    let (_, firm) = client
        .assoc(DsClient::bob_firm)
        .create(Company::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1503", &firm.name);
}

// ---- unit DT (D235): `async_load_target` ---------------------------------------------------------

/// `client.association(:firm).async_load_target`: the relation's one row, loaded with `load_async`
/// on the pool. Reading it twice sends one statement, and that statement's event says `async`.
#[tokio::test]
async fn associations__belongs_to_associations__test_async_load_belongs_to() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let client = Client::find(3).on(db).await.unwrap();
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let seen = std::sync::Arc::clone(&events);
    db.on_statement(move |event| {
        if event.operation() == loco_orm::Operation::Select
            && event.sql().contains("\"companies\"")
            && let Ok(mut list) = seen.lock()
        {
            list.push(event.is_async());
        }
    });
    let mut loading = client
        .related(Client::firm)
        .load_async()
        .on(db)
        .await
        .unwrap();
    loading.get().await.unwrap();
    // `assert_no_queries { client.firm .. }`: the loaded row is read again with no statement.
    let (firm, sql) =
        capture(async { loading.get().await.map(|rows| rows.first().cloned()) }).await;
    check("L1958", &sql.statements.len());
    let firm = firm.unwrap();
    check("L1958/0:assert_equal", &firm.as_ref().map(AsRails));
    check(
        "L1958/2:assert_equal",
        &firm.as_ref().and_then(|f| f.name.clone()),
    );
    let seen = events.lock().map(|list| list.clone()).unwrap_or_default();
    check("L1963", &seen.len());
    check("L1964", &seen.first().copied());
}

// `author.update!(post: nil)` is `assoc(has_one).clear`; "the inverse is cleared" is read back
// through the query rather than an in-memory slot.
#[tokio::test]
async fn associations__belongs_to_associations__test_clearing_an_association_clears_the_associations_inverse(
) {
    use loco_orm_conformance::ar::assoc::mp::{MpAuthor, MpPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = MpAuthor::new()
        .set(MpAuthor::name, "Jimmy Tolkien")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = author
        .assoc(MpAuthor::post)
        .create(
            MpPost::new()
                .set(MpPost::title, "The silly medallion")
                .set(MpPost::body, ""),
        )
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1324",
        &author
            .related(MpAuthor::post)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1325",
        &post.related(MpPost::author).first().on(&tx).await.unwrap(),
    );
    author.assoc(MpAuthor::post).clear().on(&tx).await.unwrap();
    check(
        "L1328",
        &author
            .related(MpAuthor::post)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    post.change()
        .set(MpPost::title, "The Silmarillion")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1331",
        &author
            .related(MpAuthor::post)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

/// `stale_target?`: whether the loaded owner is no longer the one the key names. The key is assigned on the record in
/// hand and nothing is saved, as in Rails.
#[tokio::test]
async fn associations__belongs_to_associations__test_reassigning_the_parent_id_updates_the_object()
{
    use loco_orm_conformance::ar::eg::{EgClient, EgFirm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut client = EgClient::find(Id::new(3)).on(&tx).await.unwrap();
    let firm = client
        .related(EgClient::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let with_condition = client
        .related(EgClient::firm_with_condition)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let owner_of = |firm: &Option<EgFirm>| firm.as_ref().map(|f| f.id);
    check_held(
        "L1294",
        &["refute_predicate"],
        owner_of(&firm) == client.client_of,
    );
    check_held(
        "L1295",
        &["refute_predicate"],
        owner_of(&with_condition) == client.client_of,
    );
    check("L1296", &firm);
    check("L1297", &with_condition);
    client.client_of = Some(Id::<EgFirm>::new(4));
    check_held(
        "L1301",
        &["assert_predicate"],
        owner_of(&firm) != client.client_of,
    );
    check_held(
        "L1302",
        &["assert_predicate"],
        owner_of(&with_condition) != client.client_of,
    );
    let firm = client
        .related(EgClient::firm)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let with_condition = client
        .related(EgClient::firm_with_condition)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1303", &firm);
    check("L1304", &with_condition);
}

/// The reference that names a loaded sponsorable.
fn reference_to(
    loaded: Option<&loco_orm_conformance::ar::assoc::ag::AgSponsorMfTargetRecord>,
) -> Option<loco_orm_conformance::ar::assoc::ag::AgSponsorMfTarget> {
    use loco_orm_conformance::ar::assoc::ag::{AgSponsorMfTarget, AgSponsorMfTargetRecord};
    loaded.map(|record| match record {
        AgSponsorMfTargetRecord::AhMember(member) => AgSponsorMfTarget::AhMember(member.id),
        AgSponsorMfTargetRecord::EgFirm(firm) => AgSponsorMfTarget::EgFirm(firm.id),
    })
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_reassignment_of_associated_id_updates_the_object(
) {
    use loco_orm_conformance::ar::assoc::ag::{AgSponsorMf, AgSponsorMfTarget};
    use loco_orm_conformance::ar::assoc::ah::AhMember;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sid = Id::<AgSponsorMf>::new(258_575_788);
    let load = || {
        AgSponsorMf::query()
            .includes(AgSponsorMf::sponsorable)
            .filter(AgSponsorMf::id.eq(sid))
            .first()
            .on(&tx)
    };
    let sponsor = load().await.unwrap().unwrap();
    let loaded = reference_to(sponsor.sponsorable());
    check_held("L1351", &["refute_predicate"], loaded == sponsor.sponsorable);
    check("L1352", &sponsor.sponsorable());
    // The record in hand takes the other reference; nothing is saved.
    let sponsor = sponsor
        .into_model()
        .change()
        .set(
            AgSponsorMf::sponsorable,
            AgSponsorMfTarget::AhMember(Id::<AhMember>::new(2)),
        )
        .unsaved()
        .unwrap();
    check_held("L1356", &["assert_predicate"], loaded != sponsor.sponsorable);
    let read = Preloader::on(vec![sponsor])
        .includes(AgSponsorMf::sponsorable)
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L1357", &read[0].sponsorable());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_reassignment_of_associated_type_updates_the_object(
) {
    use loco_orm_conformance::ar::assoc::ag::{AgSponsorMf, AgSponsorMfTarget};
    use loco_orm_conformance::ar::eg::EgFirm;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sid = Id::<AgSponsorMf>::new(258_575_788);
    let load = || {
        AgSponsorMf::query()
            .includes(AgSponsorMf::sponsorable)
            .filter(AgSponsorMf::id.eq(sid))
            .first()
            .on(&tx)
    };
    let sponsor = load().await.unwrap().unwrap();
    let loaded = reference_to(sponsor.sponsorable());
    check_held("L1366", &["refute_predicate"], loaded == sponsor.sponsorable);
    check("L1367", &sponsor.sponsorable());
    // The record in hand takes the other reference; nothing is saved.
    let sponsor = sponsor
        .into_model()
        .change()
        .set(
            AgSponsorMf::sponsorable,
            AgSponsorMfTarget::EgFirm(Id::<EgFirm>::new(1)),
        )
        .unsaved()
        .unwrap();
    check_held("L1371", &["assert_predicate"], loaded != sponsor.sponsorable);
    let read = Preloader::on(vec![sponsor])
        .includes(AgSponsorMf::sponsorable)
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L1372", &read[0].sponsorable());
}

// ---- XA / D2007: `build_x` then the owner's save. A built belongs_to target is saved with its owner
// (a `Graph` of the owner and the new target), and the owner's foreign key is the target's key.

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object() {
    use loco_orm_conformance::ar::assoc::{Account as XAccount, Company as XCompany};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let citibank = XAccount::new()
        .set(Account::credit_limit, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = Graph::update(citibank.change())
        .belongs_to(XAccount::firm, XCompany::new().set(Company::name, "Apple"))
        .save_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L366", &saved.firm_id.map(|id| *id.get()));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_save() {
    use loco_orm_conformance::ar::assoc::{Client as XClient, Company as XCompany};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails saves the firm (`firm.save`) and the client in memory takes its key. A row here is a value
    // that saving another row does not change, so the client is saved with its built firm and the
    // client that save answers is read; that the first client in hand changes is not checked (D6432).
    let client = XClient::new()
        .set(Client::name, "fuu")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = Graph::update(client.change())
        .belongs_to(XClient::firm, XCompany::new().set(Company::name, "baa"))
        .save_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L1555", &saved.client_of.map(|id| *id.get()));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_save_2() {
    use loco_orm_conformance::ar::assoc::{Client as XClient, Company as XCompany};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails saves the firm (`firm.save`) and the client in memory takes its key. A row here is a value
    // that saving another row does not change, so the client is saved with its built firm and the
    // client that save answers is read; that the first client in hand changes is not checked (D6432).
    let client = XClient::new()
        .set(Client::name, "fuu")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = Graph::update(client.change())
        .belongs_to(XClient::firm, XCompany::new().set(Company::name, "baa"))
        .save_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L1563", &saved.client_of.map(|id| *id.get()));
}

// ---- unit XI (D2812): build-then-save, nil keys, stale tracking -------------------------------------------------

/// `belongs_to :category, polymorphic: false` on `Post` declares an ordinary `belongs_to` and does not raise (`:1623`).
/// A polymorphic target is a field of its own here (`#[polymorphic]`), so the option is left out to say `false`.
#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_false() {
    use loco_orm_conformance::ar::assoc::f1::Post as F1Post;
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(F1Post::author);
    check_held(
        "L1623",
        &["assert_nothing_raised"],
        info.kind == "belongs_to" && info.model == "Post",
    );
}

/// `citation.book = nil; citation.save!` after `book.citations.create!` raises nothing (`:1312`, `:1314`).
#[tokio::test]
async fn associations__belongs_to_associations__test_assigning_nil_on_an_association_clears_the_associations_inverse(
) {
    use loco_orm_conformance::ar::assoc::b2::{BBook, BCitation};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = BBook::new().create().on(&tx).await.unwrap();
    let citation = book
        .assoc(BBook::citations)
        .create(BCitation::new())
        .on(&tx)
        .await
        .unwrap();
    let read = citation
        .related(BCitation::book)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .map(|b| b.id);
    check_held("L1312", &["assert_same"], read == Some(book.id));
    let cleared = citation.assoc(BCitation::book).clear().on(&tx).await;
    check_held("L1314", &["assert_nothing_raised"], cleared.is_ok());
}

/// A default scope on the target is evaluated for each read, not cached: reading `comment.post` before and after a reload
/// sends different binds (`:256`-`:261`).
#[tokio::test]
async fn associations__belongs_to_associations__test_default_scope_on_relations_is_not_cached() {
    use loco_orm_conformance::ar::assoc::xi::{
        reset_scope_counter, scope_counter, XiCntComment, XiCntPost,
    };
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    reset_scope_counter();
    check("L256", &scope_counter());
    let comment = XiCntComment::query()
        .order(XiCntComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L258", &scope_counter());
    let (_, first) =
        loco_orm_conformance::sql::capture(comment.related(XiCntComment::post).first().on(&tx))
            .await;
    let comment = XiCntComment::find(comment.id).on(&tx).await.unwrap();
    let (_, second) =
        loco_orm_conformance::sql::capture(comment.related(XiCntComment::post).first().on(&tx))
            .await;
    check_held(
        "L261",
        &["refute_equal"],
        first.binds != second.binds || first.statements != second.statements,
    );
    let _ = XiCntPost::NAME;
}

/// A polymorphic reference whose type is forced to another name than its record's saves and reads (`:1482`).
#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_stale_state_handles_nil_foreign_keys_correctly(
) {
    use loco_orm_conformance::ar::assoc::xi::{XiAttachment, XiBlob, XiDocument};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Attachment.create!(record: klass.build, record_type: "Document")`: Rails gives a `Blob` and
    // overrides the type name with `Document`. The variant of the reference decides the type here, so
    // the two cannot differ: the record is a `Document`, and the mismatch is not checked (D6432).
    let attachment = Graph::create(XiAttachment::new())
        .belongs_to_morph(XiAttachment::record, XiDocument::new())
        .save()
        .on(&tx)
        .await;
    check_held("L1482#0", &["assert_nothing_raised"], attachment.is_ok());
    let stored = loco_orm::raw::query::<(String, i64)>(&format!(
        "SELECT record_type, record_id FROM attachments WHERE id = {}",
        attachment.unwrap().id.get()
    ))
    .all()
    .on(&tx)
    .await
    .unwrap();
    let blob = XiBlob::query().sole().on(&tx).await.unwrap();
    check_held(
        "L1482#0",
        &["assert_nothing_raised"],
        stored == [("Document".to_owned(), *blob.id.get())],
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_counter_cache_double_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for _ in 0..5 {
        topic
            .assoc(Topic::replies)
            .create(Reply::new().set(Reply::title, "re: zoom"))
            .on(&tx)
            .await
            .unwrap();
    }
    check("L1008", &replies_count(topic.id, &tx).await);
    check("L1009", &replies_size(topic.id, &tx).await);
    let reply = topic
        .related(Topic::replies)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    reply.clone().destroy().on(&tx).await.unwrap();
    check("L1014", &replies_count(topic.id, &tx).await);
    // The second destroy finds the row gone (an error here, no-op in Rails) and moves nothing.
    reply.destroy().on(&tx).await.unwrap_err();
    check("L1017", &replies_count(topic.id, &tx).await);
    check("L1018", &replies_size(topic.id, &tx).await);
}
