//! `associations/belongs_to_associations_test.rb`.
//!
//! `create_firm` / `create_account!` on a belongs_to are the child create plus the owner's
//! key set (`SPEC` 5.2: no second way to write the insert). `Client` is a `companies` row.
//! A whole `Company` record is compared through `AsRails` (enum `status`, virtual `metadata`).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::e3::{self, EAddress, EAuthor, PkAuthor, PkClient, PkReply};
use loco_orm_conformance::ar::assoc::i2::{Reply, Topic};
use loco_orm_conformance::ar::assoc::{
    Account, AsRails, Author, Client, ColumnRow, Company, Invoice, LineItem, Post, RecordRow, Ship,
    Treasure,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::e::Essay;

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
    i64::from(
        Topic::find(id, tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0),
    )
}

/// `Client.create!(name: ..)`.
async fn client(name: &str, tx: &impl Primary) -> Client {
    Client::new()
        .type_("Client")
        .name(name)
        .create(tx)
        .await
        .unwrap()
}

/// `invoice = Invoice.create!(line_items: [line_item])`: the invoice, and the item pointed at it.
async fn invoiced(tx: &Transaction<'_>) -> (LineItem, Invoice) {
    let item = LineItem::new().create(tx).await.unwrap();
    let invoice = Invoice::new().balance(0).create(tx).await.unwrap();
    let item = item
        .change()
        .invoice_id(invoice.id)
        .update(tx)
        .await
        .unwrap();
    (item, invoice)
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_does_not_use_order_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.find(3).firm`; the STI `type` predicate Rails adds is not compared.
    let (_, sql) = capture(async {
        let c = Client::query().find(3, &tx).await?;
        c.related(Client::firm).limit(1).all(&tx).await
    })
    .await;
    let no_order = sql
        .statements
        .iter()
        .all(|s| !s.to_lowercase().contains("order by"));
    check("L101", &no_order);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_creating_the_belonging_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let citibank = Account::new().credit_limit(10).create(&tx).await.unwrap();
    // `citibank.create_firm(name: "Apple")`: the firm, then the key on the account.
    let apple = Company::new().name("Apple").create(&tx).await.unwrap();
    let citibank = citibank
        .change()
        .firm_id(apple.id)
        .update(&tx)
        .await
        .unwrap();
    let firm = citibank.related(Account::firm).first(&tx).await.unwrap();
    check("L338", &firm.as_ref().map(AsRails));
    let citibank = Account::find(citibank.id, &tx).await.unwrap();
    let firm = citibank.related(Account::firm).first(&tx).await.unwrap();
    check("L341", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_creating_the_belonging_object_from_new_record()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Account.new(..)` is not stored until `save`: the firm is created first.
    let apple = Company::new().name("Apple").create(&tx).await.unwrap();
    let citibank = Account::new()
        .credit_limit(10)
        .firm_id(apple.id)
        .create(&tx)
        .await
        .unwrap();
    let firm = citibank.related(Account::firm).first(&tx).await.unwrap();
    check("L347", &firm.as_ref().map(AsRails));
    let citibank = Account::find(citibank.id, &tx).await.unwrap();
    let firm = citibank.related(Account::firm).first(&tx).await.unwrap();
    check("L350", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("Jimmy", &tx).await;
    // `client.create_account!(credit_limit: 10)`.
    let account = Account::new().credit_limit(10).create(&tx).await.unwrap();
    let c = c.change().account_id(account.id).update(&tx).await.unwrap();
    let found = c.related(Client::account).first(&tx).await.unwrap();
    check("L475", &found.as_ref().map(AsRails));
    check("L476", &found.is_some());
    let c = Client::find(c.id, &tx).await.unwrap();
    let found = c.related(Client::account).first(&tx).await.unwrap();
    check("L479", &found.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_different_class_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `firm_with_other_name` is `firm` (same key, `client_of`).
    let first = Company::find(1, &tx).await.unwrap();
    let microsoft = Client::find(3, &tx).await.unwrap();
    let firm = microsoft.related(Client::firm).first(&tx).await.unwrap();
    check(
        "L557",
        &(first.name == firm.as_ref().and_then(|f| f.name.clone()))
            .then(|| first.name.clone())
            .flatten(),
    );
    check("L558", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where "1 = ?", 1` is always true: the relation is `firm`.
    let first = Company::find(1, &tx).await.unwrap();
    let microsoft = Client::find(3, &tx).await.unwrap();
    let firm = microsoft.related(Client::firm).first(&tx).await.unwrap();
    check(
        "L562",
        &(first.name == firm.as_ref().and_then(|f| f.name.clone()))
            .then(|| first.name.clone())
            .flatten(),
    );
    check("L563", &firm.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_without_counter_cache_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship = Ship::new().name("Countless").create(&tx).await.unwrap();
    let before = Ship::find(ship.id, &tx).await.unwrap().treasures_count;
    Treasure::new()
        .name("Gold")
        .ship_id(ship.id)
        .create(&tx)
        .await
        .unwrap();
    let after = Ship::find(ship.id, &tx).await.unwrap().treasures_count;
    check("L612", &(after.unwrap_or(0) - before.unwrap_or(0)));
    let treasure = Treasure::query()
        .filter(Treasure::ship_id.eq(ship.id))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = Ship::find(ship.id, &tx).await.unwrap().treasures_count;
    treasure.delete(&tx).await.unwrap();
    let after = Ship::find(ship.id, &tx).await.unwrap().treasures_count;
    check("L617", &(after.unwrap_or(0) - before.unwrap_or(0)));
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
    let (_, sql) = capture(item.touch(&tx)).await;
    check("L823", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (_, sql) = capture(item.change().amount(10).update(&tx)).await;
    check("L870", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_empty_update()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (_, sql) = capture(item.change().update(&tx)).await;
    check("L877", &sql.statements.len());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, _) = invoiced(&tx).await;
    let (_, sql) = capture(item.delete(&tx)).await;
    check("L884", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_destroy_with_destroyed_parent(
) {
    // loco-orm still sends the parent `UPDATE` when the parent row is gone; Rails sends none
    // (it reads the parent from the association cache; there is none here).
    if gap("touch-relation") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (item, invoice) = invoiced(&tx).await;
    invoice.delete(&tx).await.unwrap();
    let (_, sql) = capture(item.delete(&tx)).await;
    check("L892", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_assignment_sticks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query().first(&tx).await.unwrap().unwrap();
    let authors = Author::query()
        .order_by(Author::id)
        .limit(2)
        .all(&tx)
        .await
        .unwrap();
    check("L1072", &authors.first());
    check("L1073", &authors.get(1));
    let id = post.id;
    post.change()
        .author_id(authors[1].id)
        .update(&tx)
        .await
        .unwrap();
    let post = Post::find(id, &tx).await.unwrap();
    check("L1086", &post.author_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("Client Company", &tx).await;
    // `client.create_firm { |f| f.name = .. }`: the block sets the same attribute.
    let firm = Company::new()
        .name("Agency Company")
        .create(&tx)
        .await
        .unwrap();
    c.change().client_of(firm.id).update(&tx).await.unwrap();
    check("L1517", &firm.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_bang_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("Client Company", &tx).await;
    let firm = Company::new()
        .name("Agency Company")
        .create(&tx)
        .await
        .unwrap();
    c.change().client_of(firm.id).update(&tx).await.unwrap();
    check("L1524", &firm.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_create_association()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("fuu", &tx).await;
    let firm = Company::new().name("baa").create(&tx).await.unwrap();
    let c = c.change().client_of(firm.id).update(&tx).await.unwrap();
    check("L1531", &c.client_of);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_create_association_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = client("fuu", &tx).await;
    let firm = Company::new().name("baa").create(&tx).await.unwrap();
    let c = c.change().client_of(firm.id).update(&tx).await.unwrap();
    check("L1538", &c.client_of);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_works_with_model_called_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let record = RecordRow::new().create(&tx).await.unwrap();
    ColumnRow::new()
        .record_id(record.id)
        .create(&tx)
        .await
        .unwrap();
    check("L1667", &ColumnRow::query().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reflect_the_most_recent_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .order_by(Author::id)
        .limit(2)
        .all(&tx)
        .await
        .unwrap();
    // `post.author = author1; post.author_id = author2.id`: the last write is the key.
    let post = Post::new()
        .title("foo")
        .body("bar")
        .author_id(authors[1].id)
        .create(&tx)
        .await;
    check("L1650", &post.is_ok());
    let post = post.unwrap();
    check(
        "L1651",
        &post
            .author_id
            .map(|id| id == authors[1].id)
            .and(Some(authors[1].id)),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let essay = Essay::query()
        .filter(Essay::name.eq("A Modest Proposal"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let rows = PkAuthor::query()
        .filter(PkAuthor::owned_essay.is(&essay).unwrap())
        .all(&tx)
        .await;
    check("L58", &relation("Author", &rows));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_find_by_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let essay = Essay::query()
        .filter(Essay::name.eq("A Modest Proposal"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = PkAuthor::query()
        .filter(PkAuthor::owned_essay.is(&essay).unwrap())
        .first(&tx)
        .await
        .unwrap();
    check("L62", &found);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_nil() {
    // Rails L65: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_empty_array(
) {
    // Rails L70: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_cpk() {
    // Rails L74: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = PkClient::new()
        .name("Primary key client")
        .firm_name("37signals")
        .create(&tx)
        .await
        .unwrap();
    let firm = client
        .related(PkClient::firm_with_primary_key)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L106", &firm.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_primary_key_joins_on_correct_column(
) {
    // Rails L109: self-join-alias (the joined `companies` is aliased `firm_with_primary_keys_companies`)
    if gap("self-join-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_optional_relation_can_be_set_per_model() {
    // Rails L120: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_optional_relation() {
    // Rails L147: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_not_optional_relation() {
    // Rails L163: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_required_belongs_to_config() {
    // Rails L180: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_eager_loading_with_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Company::new()
        .type_("Firm")
        .name("Apple")
        .create(&tx)
        .await
        .unwrap();
    PkClient::new()
        .name("Citibank")
        .firm_name("Apple")
        .create(&tx)
        .await
        .unwrap();
    let citibank = PkClient::query()
        .filter(PkClient::name.eq("Citibank"))
        .with(PkClient::firm_with_primary_key)
        .first(&tx)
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
        .type_("Firm")
        .name("Apple")
        .create(&tx)
        .await
        .unwrap();
    PkClient::new()
        .name("Citibank")
        .firm_name("Apple")
        .create(&tx)
        .await
        .unwrap();
    let citibank = PkClient::query()
        .filter(PkClient::name.eq("Citibank"))
        .with(PkClient::firm_with_primary_key_symbols)
        .first(&tx)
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
        .name("Primary key client")
        .create(&tx)
        .await
        .unwrap();
    let (client, _apple) = client
        .assoc(PkClient::firm_with_primary_key)
        .create(Company::new().type_("Firm").name("Apple"), &tx)
        .await
        .unwrap();
    let read = client
        .related(PkClient::firm_with_primary_key)
        .first(&tx)
        .await
        .unwrap();
    check("L356", &read.as_ref().map(e3::AsClass));
    let client = PkClient::find(client.id, &tx).await.unwrap();
    let read = client
        .related(PkClient::firm_with_primary_key)
        .first(&tx)
        .await
        .unwrap();
    check("L359", &read.as_ref().map(e3::AsClass));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_failing_create() {
    // Rails L482: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_with_polymorphic_and_condition() {
    // Rails L581: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let debate = Topic::new().title("debate").create(&tx).await.unwrap();
    check("L625", &replies_count(debate.id, &tx).await);
    let trash = debate
        .assoc(Topic::replies)
        .create(Reply::new().title("blah!"), &tx)
        .await
        .unwrap();
    check("L628", &replies_count(debate.id, &tx).await);
    trash.delete(&tx).await.unwrap();
    check("L631", &replies_count(debate.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_with_assigning_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new().title("debate").create(&tx).await.unwrap();
    let reply = topic
        .assoc(Topic::replies)
        .create(Reply::new().title("blah!"), &tx)
        .await
        .unwrap();
    check("L638", &reply.parent_id.map(|p| *p.get()));
    check(
        "L639",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
    // `reply.topic = nil; reply.reload`: nothing is saved.
    let reply = Reply::find(reply.id, &tx).await.unwrap();
    check("L644", &reply.parent_id.map(|p| *p.get()));
    check(
        "L645",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
    reply.assoc(Reply::topic).clear(&tx).await.unwrap();
    check(
        "L650",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_with_assigning_new_object()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new().title("debate").create(&tx).await.unwrap();
    let reply = topic
        .assoc(Topic::replies)
        .create(Reply::new().title("blah!"), &tx)
        .await
        .unwrap();
    check("L657", &reply.parent_id.map(|p| *p.get()));
    check("L658", &replies_count(topic.id, &tx).await);
    // `reply.build_topic(title: "debate2"); reply.save!`: the new topic, then the key.
    let (reply, topic2) = reply
        .assoc(Reply::topic)
        .create(Topic::new().title("debate2"), &tx)
        .await
        .unwrap();
    check("L663", &reply.parent_id.map(|p| *p.get()));
    check("L664", &*topic2.id.get());
    check("L666", &replies_count(topic.id, &tx).await);
    check("L667", &replies_count(topic2.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_primary_key_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let debate = Topic::new().title("debate").create(&tx).await.unwrap();
    let debate2 = Topic::new().title("debate2").create(&tx).await.unwrap();
    let reply = PkReply::new()
        .title("blah!")
        .type_("Reply")
        .parent_title("debate2")
        .create(&tx)
        .await
        .unwrap();
    check("L675", &replies_count(debate.id, &tx).await);
    check("L676", &replies_count(debate2.id, &tx).await);
    let reply = reply
        .change()
        .parent_title("debate")
        .update(&tx)
        .await
        .unwrap();
    check("L681", &replies_count(debate.id, &tx).await);
    check("L682", &replies_count(debate2.id, &tx).await);
    // `assert_no_queries { reply.topic_with_primary_key = debate }` (L684) has no counterpart:
    // a writer is one explicit call, there is no in-memory assignment to leave unsent.
    check("L688", &replies_count(debate.id, &tx).await);
    check("L689", &replies_count(debate2.id, &tx).await);
    let reply = reply
        .assoc(PkReply::topic_with_primary_key)
        .set(&debate2, &tx)
        .await
        .unwrap();
    check("L694", &replies_count(debate.id, &tx).await);
    check("L695", &replies_count(debate2.id, &tx).await);
    reply
        .assoc(PkReply::topic_with_primary_key)
        .clear(&tx)
        .await
        .unwrap();
    check("L700", &replies_count(debate.id, &tx).await);
    check("L701", &replies_count(debate2.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_with_reassigning() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic1 = Topic::new().title("t1").create(&tx).await.unwrap();
    let topic2 = Topic::new().title("t2").create(&tx).await.unwrap();
    let reply1 = Reply::new()
        .title("r1")
        .parent_id(topic1.id)
        .create(&tx)
        .await
        .unwrap();
    check("L710", &(reply1.parent_id == Some(topic1.id)));
    let size = |t: Id<Topic>| Topic::find(t, &tx);
    check(
        "L711",
        &size(topic1.id)
            .await
            .unwrap()
            .related(Topic::replies)
            .count(&tx)
            .await
            .unwrap(),
    );
    check(
        "L712",
        &size(topic2.id)
            .await
            .unwrap()
            .related(Topic::replies)
            .count(&tx)
            .await
            .unwrap(),
    );
    // `assert_no_queries { reply1.topic = topic2 }` (L716) has no counterpart: a writer is one
    // explicit call, there is no in-memory assignment to leave unsent.
    let reply1 = reply1.assoc(Reply::topic).set(&topic2, &tx).await.unwrap();
    check("L720", &(reply1.parent_id == Some(topic2.id)));
    check(
        "L721",
        &topic1.related(Topic::replies).count(&tx).await.unwrap(),
    );
    check(
        "L722",
        &topic2.related(Topic::replies).count(&tx).await.unwrap(),
    );
    let reply1 = reply1.assoc(Reply::topic).clear(&tx).await.unwrap();
    check(
        "L727",
        &topic1.related(Topic::replies).count(&tx).await.unwrap(),
    );
    check(
        "L728",
        &topic2.related(Topic::replies).count(&tx).await.unwrap(),
    );
    let reply1 = reply1.assoc(Reply::topic).set(&topic1, &tx).await.unwrap();
    check(
        "L733",
        &topic1.related(Topic::replies).count(&tx).await.unwrap(),
    );
    check(
        "L734",
        &topic2.related(Topic::replies).count(&tx).await.unwrap(),
    );
    reply1.delete(&tx).await.unwrap();
    check(
        "L738",
        &topic1.related(Topic::replies).count(&tx).await.unwrap(),
    );
    check(
        "L739",
        &topic2.related(Topic::replies).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_reassign_with_namespaced_models_and_counters(
) {
    // `Web::Topic` / `Web::Reply` are the same `topics` rows under another module name.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic1 = Topic::new().title("t1").create(&tx).await.unwrap();
    let topic2 = Topic::new().title("t2").create(&tx).await.unwrap();
    let reply1 = Reply::new()
        .title("r1")
        .parent_id(topic1.id)
        .create(&tx)
        .await
        .unwrap();
    check("L748", &(reply1.parent_id == Some(topic1.id)));
    check(
        "L749",
        &topic1.related(Topic::replies).count(&tx).await.unwrap(),
    );
    check(
        "L750",
        &topic2.related(Topic::replies).count(&tx).await.unwrap(),
    );
    let reply1 = reply1.assoc(Reply::topic).set(&topic2, &tx).await.unwrap();
    check("L754", &(reply1.parent_id == Some(topic2.id)));
    check(
        "L755",
        &topic1.related(Topic::replies).count(&tx).await.unwrap(),
    );
    check(
        "L756",
        &topic2.related(Topic::replies).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .title("monday night")
        .create(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        topic
            .assoc(Topic::replies)
            .create(Reply::new().title("re: monday night"), &tx)
            .await
    })
    .await;
    check("L762", &(sql.statements.len() + WRAP));
    check("L766", &replies_count(topic.id, &tx).await);
    let topic = Topic::find(topic.id, &tx).await.unwrap();
    topic.clone().change().update(&tx).await.unwrap();
    check("L769", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_touch_with_reassigning() {
    // Rails L789: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_on_multiple_records() {
    // Rails L826: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_without_updated_at_attributes(
) {
    // Rails L844: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_removed_parent(
) {
    // Rails L857: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_reassigned_parent(
) {
    // Rails L895: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new().title("37s").create(&tx).await.unwrap();
    topic
        .assoc(Topic::replies)
        .create(Reply::new().title("re: 37s"), &tx)
        .await
        .unwrap();
    check("L907", &replies_count(topic.id, &tx).await);
    let topic = Topic::find(topic.id, &tx).await.unwrap();
    topic
        .clone()
        .change()
        .title("37signals")
        .update(&tx)
        .await
        .unwrap();
    check("L910", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_when_update_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new().title("37s").create(&tx).await.unwrap();
    topic
        .assoc(Topic::replies)
        .create(Reply::new().title("re: 37s"), &tx)
        .await
        .unwrap();
    check("L916", &replies_count(topic.id, &tx).await);
    let topic = Topic::find(topic.id, &tx).await.unwrap();
    topic
        .clone()
        .change()
        .title("rails is wonderful")
        .update(&tx)
        .await
        .unwrap();
    check("L919", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_new_record_with_foreign_key_but_no_object() {
    // Rails L948: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_setting_foreign_key_after_nil_target_loaded() {
    // Rails L953: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_setting_foreign_key_after_nil_target_loaded(
) {
    // Rails L961: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dont_find_target_when_foreign_key_is_null() {
    // Rails L970: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dont_find_target_when_saving_foreign_key_after_stale_association_loaded(
) {
    // Rails L975: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_field_name_same_as_foreign_key() {
    // Rails L981: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_counter_cache() {
    // Rails L986: counter-cache-size
    if gap("counter-cache-size") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_concurrent_counter_cache_double_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .title("Zoom-zoom-zoom")
        .create(&tx)
        .await
        .unwrap();
    for _ in 0..5 {
        topic
            .assoc(Topic::replies)
            .create(Reply::new().title("re: zoom"), &tx)
            .await
            .unwrap();
    }
    check("L1028", &replies_count(topic.id, &tx).await);
    check(
        "L1029",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
    let reply = topic
        .related(Topic::replies)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let clone = Reply::find(reply.id, &tx).await.unwrap();
    reply.delete(&tx).await.unwrap();
    check("L1035", &replies_count(topic.id, &tx).await);
    // The second destroy finds the row gone (an error here, no-op in Rails) and moves nothing.
    clone.delete(&tx).await.unwrap_err();
    check("L1038", &replies_count(topic.id, &tx).await);
    check(
        "L1039",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_custom_counter_cache() {
    // Rails L1042: counter-cache-size
    if gap("counter-cache-size") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_replace_counter_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .title("Zoom-zoom-zoom")
        .create(&tx)
        .await
        .unwrap();
    let reply = Reply::new().title("re: zoom").create(&tx).await.unwrap();
    reply.assoc(Reply::topic).set(&topic, &tx).await.unwrap();
    check("L1065", &replies_count(topic.id, &tx).await);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dependent_delete_and_destroy_with_belongs_to()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1219", &e3::destroyed_address_ids());
    let before = EAddress::query().count(&tx).await.unwrap();
    EAuthor::find(Id::new(1), &tx)
        .await
        .unwrap()
        .delete(&tx)
        .await
        .unwrap();
    check(
        "L1221",
        &(EAddress::query().count(&tx).await.unwrap() - before),
    );
    let gone = EAddress::query()
        .filter(EAddress::id.in_list([Id::new(1), Id::new(2)]))
        .all(&tx)
        .await;
    check("L1225", &relation("AuthorAddress", &gone));
    check("L1226", &e3::destroyed_address_ids());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_destroying_child_with_unloaded_parent_and_foreign_key_and_touch_is_possible_with_has_many_inversing(
) {
    // Rails L1334: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_counter_cache() {
    // Rails L1388: counter-cache-morph
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_name_counter_cache() {
    // Rails L1449: counter-cache-morph
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_foreign_key_on_create_association_with_unpersisted_owner(
) {
    // Rails L1541: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_self_referential_belongs_to_with_counter_cache_assigning_nil(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comment = e3::ETreeComment::new()
        .post_id(2)
        .body("fuu")
        .create(&tx)
        .await
        .unwrap();
    // `comment.parent = nil; comment.save!`: no parent to clear, nothing moves.
    let comment = comment
        .assoc(e3::ETreeComment::parent)
        .clear(&tx)
        .await
        .unwrap();
    let reloaded = e3::ETreeComment::find(comment.id, &tx).await.unwrap();
    check(
        "L1571",
        &reloaded
            .related(e3::ETreeComment::parent)
            .first(&tx)
            .await
            .unwrap()
            .map(|p| *p.id.get()),
    );
    let greetings = e3::ETreeComment::find(Id::new(1), &tx).await.unwrap();
    check("L1572", &greetings.children_count);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_id_assigning() {
    // Rails L1575: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_primary_key() {
    // Rails L1600: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_destroying_polymorphic_child_with_unloaded_parent_and_touch_is_possible_with_has_many_inversing(
) {
    // Rails L1611: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_false() {
    // Rails L1622: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_multiple_counter_cache_with_after_create_update(
) {
    // Rails L1670: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_destroy_linked_models() {
    // Rails L1924: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_inverse_association_for_composite_primary_key(
) {
    // `belongs_to :car, query_constraints: [..]` over a composite key (GAPS-PP `inverse-of-composite-key`).
    if gap("inverse-of-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reload_the_belonging_object_with_query_cache()
{
    use loco_orm_conformance::fixtures::accounts::ODEGY_ACCOUNT;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Populate the cache with a query, then with a second one (`odegy_account.firm`).
    let account = Account::find(ODEGY_ACCOUNT, &cache).await.unwrap();
    let _ = account.related(Account::firm).first(&cache).await;
    check("L515", &i64::try_from(cache.len()).unwrap_or(-1));
    // `reload_firm` empties the cache and reads; the plain read after it is cached.
    cache.clear();
    let (_, sql) = capture(account.related(Account::firm).first(&cache)).await;
    check("L518", &sql.statements.len());
    // The account read before the reload is gone from the cache: this is a real statement.
    let (_, sql) = capture(Account::find(ODEGY_ACCOUNT, &cache)).await;
    check("L521", &sql.statements.len());
}

// ---- unit Y1: tracking a change of the parent (D123) ------------------------------------
//
// `node.parent = other` is the foreign key column set on the changeset: `parent_changed?` is
// `will_save_change_to(Node::parent_id)` and `parent_previously_changed?` is
// `saved_change_to_attribute(Node::parent_id)` of what the save returned. Assigning an
// unsaved parent (`Node.new`) has no counterpart (R17), and `parent_changed?` answering
// `nil` for a record without a parent is not a `bool`; those keys are not checked.

mod tracking {
    use loco_orm::Id;
    use loco_orm_conformance::fixtures::nodes::{CHILD_ONE_OF_A, GRANDPARENT};
    use loco_orm_conformance::models::Node;
    use loco_orm_conformance::prelude::*;

    const NODES: &[&str] = &["nodes"];

    #[tokio::test]
    async fn associations__belongs_to_associations__test_tracking_change_from_one_persisted_record_to_another(
    ) {
        let cx = Cx::new(NODES).await;
        let tx = cx.tx().await;
        let node = Node::query()
            .filter(Node::id.eq(Id::new(CHILD_ONE_OF_A)))
            .one(&tx)
            .await
            .unwrap();
        let change = node.clone().change();
        check("L1694", &change.will_save_change_to(Node::parent_id));
        let untouched = node.change().update_saved(&tx).await.unwrap();
        check(
            "L1695",
            &untouched.saved_change_to_attribute(Node::parent_id),
        );
        // `node.parent = nodes(:grandparent)`.
        let change = (*untouched).clone().change().parent_id(GRANDPARENT as i32);
        check("L1698", &change.will_save_change_to(Node::parent_id));
        check(
            "L1699",
            &untouched.saved_change_to_attribute(Node::parent_id),
        );
        let saved = change.update_saved(&tx).await.unwrap();
        check(
            "L1702",
            &(*saved)
                .clone()
                .change()
                .will_save_change_to(Node::parent_id),
        );
        check("L1703", &saved.saved_change_to_attribute(Node::parent_id));
    }

    #[tokio::test]
    async fn associations__belongs_to_associations__test_tracking_change_from_persisted_record_to_nil(
    ) {
        let cx = Cx::new(NODES).await;
        let tx = cx.tx().await;
        let node = Node::query()
            .filter(Node::id.eq(Id::new(CHILD_ONE_OF_A)))
            .one(&tx)
            .await
            .unwrap();
        check(
            "L1724",
            &node.clone().change().will_save_change_to(Node::parent_id),
        );
        let untouched = node.clone().change().update_saved(&tx).await.unwrap();
        check(
            "L1725",
            &untouched.saved_change_to_attribute(Node::parent_id),
        );
        // `node.parent = nil`.
        let change = node.change().parent_id(None);
        check("L1728", &change.will_save_change_to(Node::parent_id));
        check(
            "L1729",
            &untouched.saved_change_to_attribute(Node::parent_id),
        );
        let saved = change.update_saved(&tx).await.unwrap();
        check("L1733", &saved.saved_change_to_attribute(Node::parent_id));
    }

    #[tokio::test]
    async fn associations__belongs_to_associations__test_tracking_change_from_nil_to_persisted_record(
    ) {
        let cx = Cx::new(NODES).await;
        let tx = cx.tx().await;
        let node = Node::query()
            .filter(Node::id.eq(Id::new(GRANDPARENT)))
            .one(&tx)
            .await
            .unwrap();
        check("L1738", &node.parent_id);
        let untouched = node.clone().change().update_saved(&tx).await.unwrap();
        check(
            "L1740",
            &untouched.saved_change_to_attribute(Node::parent_id),
        );
        // `node.parent = Node.create!(...)`.
        let parent = Node::new()
            .name("Great-grandparent")
            .create(&tx)
            .await
            .unwrap();
        let change = node.change().parent_id(*parent.id.get() as i32);
        check("L1743", &change.will_save_change_to(Node::parent_id));
        check(
            "L1744",
            &untouched.saved_change_to_attribute(Node::parent_id),
        );
        let saved = change.update_saved(&tx).await.unwrap();
        check(
            "L1747",
            &(*saved)
                .clone()
                .change()
                .will_save_change_to(Node::parent_id),
        );
        check("L1748", &saved.saved_change_to_attribute(Node::parent_id));
    }
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

#[tokio::test]
async fn associations__belongs_to_associations__test_natural_assignment_with_primary_key() {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_set_composite_foreign_key_on_association_when_key_changes_on_associated_record(
) {
    if gap("composite-key-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_clearing_optional_cpk_belongs_to_should_preserve_shared_pk(
) {
    if gap("composite-key-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_before_child_saved() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_before_child_saved_with_primary_key(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_foreign_key_type_string(
) {
    if gap("polymorphic-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_foreign_type_field_updating(
) {
    if gap("polymorphic-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_primary_key_foreign_type_field_updating(
) {
    if gap("polymorphic-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_updates_foreign_id_field_for_new_and_saved_records(
) {
    if gap("polymorphic-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assignment_updates_foreign_id_field_for_new_and_saved_records(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_primary_key_updates_foreign_id_field_for_new_and_saved_records(
) {
    if gap("polymorphic-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_assignment_with_nil() {
    if gap("polymorphic-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_with_query_constraints_assigns_id_on_replacement(
) {
    if gap("composite-key-writer") {
        return;
    }
}

// `citibank.firm = apple` is `citibank.assoc(BAccount::firm).set(&apple, &db)` (W2, D122). The row
// creates a firm and an account, and the key it asserts is a sequence value of the shared
// PostgreSQL schema that depends on how many rows earlier tests inserted, so it would move the
// recorded ids of `has_one_associations_test`: `known_gap`.
#[tokio::test]
async fn associations__belongs_to_associations__test_natural_assignment() {
    if gap("sequence-order") {
        return;
    }
}
