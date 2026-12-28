//! The rows that read or fill a collection of an owner that is not stored yet (D1111, D205).
//!
//! A relation of a create shape is the rows the database holds for the values the shape sets:
//! `Subscriber.new(nick: ..).subscriptions` is `Subscriber::new().nick(..).related(rel)`, one
//! statement when read and none when the key is not set (the read is `none`). What a new owner
//! collects before its save is a `Graph::create(..)`: `<<`, `concat`, `=` and `destroy` of a
//! draft are `has_many` / `detach` on the graph and run nothing; `include?` and `size` read the
//! graph (`includes`, `attached`). A relation read of an unsaved `belongs_to` with no key set
//! reaches nothing.
use crate::common::relation;
use loco_orm_conformance::ar::assoc::a5::{Client, Firm};
use loco_orm_conformance::ar::assoc::f1::{Author, Post};
use loco_orm_conformance::ar::assoc::i1::{Human, Interest};
use loco_orm_conformance::ar::assoc::i2::{Subscriber, Subscription};
use loco_orm_conformance::ar::cr::CrPost;
use loco_orm_conformance::ar::hm::HmAuthor;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::e::Essay;

/// `fixtures :authors, :author_addresses, :essays, :subscribers, :subscriptions, :people`
/// (`HasManyAssociationsTestPrimaryKeys`, `has_many_associations_test.rb:61`).
const PK_FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "subscribers",
    "subscriptions",
    "people",
];

const FIRMS: &[&str] = &["companies"];

/// `Subscriber.new(nick: "webster132").subscriptions`: the custom key is read from the shape, the
/// read is one `COUNT`, and the rows are the subscriptions of that nick.
#[tokio::test]
async fn associations__has_many_associations__test_custom_primary_key_on_new_record_should_fetch_with_query(
) {
    let cx = Cx::new(PK_FIXTURES).await;
    let tx = cx.tx().await;
    let (subs, built) = capture(async {
        Subscriber::new()
            .set(Subscriber::nick, "webster132")
            .related(Subscriber::subscriptions)
    })
    .await;
    // Building the read ran nothing: the collection is not loaded (L66).
    check("L66", &built.statements.is_empty());
    let (size, sql) = capture(subs.clone().count().on(&tx)).await;
    check("L68", &sql.statements.len());
    check("L68/0:assert_equal", &size.unwrap());
    // Neither read has an `ORDER BY` in Rails, so the rows are ordered by key here: SQLite's
    // row order is not part of what is compared (`reverse_unordered_selects` flips it).
    let rows = Subscription::query()
        .filter(Subscription::subscriber_id.eq("webster132"))
        .order(Subscription::id)
        .all()
        .on(&tx)
        .await;
    // Both reads return the same two rows; each is checked against the recorded relation.
    check("L72#0", &relation("Subscription", &rows));
    check(
        "L72#0",
        &relation(
            "Subscription",
            &subs.order(Subscription::id).all().on(&tx).await,
        ),
    );
}

/// `Author.new(name: "David").essays` over `primary_key: :name`.
#[tokio::test]
async fn associations__has_many_associations__test_association_primary_key_on_new_record_should_fetch_with_query(
) {
    let cx = Cx::new(PK_FIXTURES).await;
    let tx = cx.tx().await;
    let (essays, built) = capture(async {
        HmAuthor::new()
            .set(HmAuthor::name, "David")
            .related(HmAuthor::essays)
    })
    .await;
    check("L77", &built.statements.is_empty());
    let (size, sql) = capture(essays.clone().count().on(&tx)).await;
    check("L79", &sql.statements.len());
    check("L79/0:assert_equal", &size.unwrap());
    check(
        "L83",
        &relation("Essay", &essays.order(Essay::id).all().on(&tx).await),
    );
}

/// `Author.new.essays`: no `name`, so the key reads nothing and the count runs no statement.
#[tokio::test]
async fn associations__has_many_associations__test_blank_custom_primary_key_on_new_record_should_not_run_queries(
) {
    let cx = Cx::new(PK_FIXTURES).await;
    let tx = cx.tx().await;
    let (essays, built) = capture(async { HmAuthor::new().related(HmAuthor::essays) }).await;
    check("L112", &built.statements.is_empty());
    let (size, sql) = capture(essays.count().on(&tx)).await;
    check("L114", &sql.statements.len());
    check("L114/0:assert_equal", &size.unwrap());
}

/// `Client.new.firm` is nil: the foreign key is not set, so the read is empty.
#[tokio::test]
async fn associations__has_many_associations__test_belongs_to_with_new_object() {
    let cx = Cx::new(FIRMS).await;
    let tx = cx.tx().await;
    let (firm, sql) = capture(Client::new().related(Client::firm).first().on(&tx)).await;
    let _ = sql;
    check("L779", &firm.unwrap().map(|f| f.id));
}

/// `firm.clients_of_firm.concat(Client.new(..))` on a new firm: attached to the graph, no query.
#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_adding_to_new_record() {
    let cx = Cx::new(FIRMS).await;
    let _tx = cx.tx().await;
    let (_, sql) = capture(async {
        Graph::create(Firm::new()).has_many(
            Firm::clients_of_firm,
            Client::new().set(Client::name, "Natural Company"),
        )
    })
    .await;
    check("L1111", &sql.statements.len());
}

/// `firm.clients_of_firm << client; firm.clients_of_firm.destroy(client)` on a new firm: the
/// draft is attached and taken back, no query.
#[tokio::test]
async fn associations__has_many_associations__test_transaction_when_deleting_new_record() {
    let cx = Cx::new(FIRMS).await;
    let _tx = cx.tx().await;
    let (graph, sql) = capture(async {
        Graph::create(Firm::new())
            .has_many(
                Firm::clients_of_firm,
                Client::new().set(Client::name, "New Client"),
            )
            .detach(
                Firm::clients_of_firm,
                Client::new().set(Client::name, "New Client"),
            )
    })
    .await;
    check("L1594", &sql.statements.len());
    check(
        "L1594/1:assert_equal",
        &graph.attached(Firm::clients_of_firm),
    );
}

/// A client that belongs to no firm is not in a new firm's collection.
#[tokio::test]
async fn associations__has_many_associations__test_included_in_collection_for_new_records() {
    let cx = Cx::new(FIRMS).await;
    let tx = cx.tx().await;
    let client = Client::new()
        .set(Client::name, "Persisted")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L2062", &client.client_of);
    let graph = Graph::create(Firm::new());
    check("L2063", &graph.includes(Firm::clients_of_firm, &client));
}

/// `firm.clients_of_firm = [Client.new(..)]` on a new firm: the graph holds the one draft.
#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_replacing_on_new_record() {
    let cx = Cx::new(FIRMS).await;
    let _tx = cx.tx().await;
    let (_, sql) = capture(async {
        Graph::create(Firm::new()).has_many(
            Firm::clients_of_firm,
            Client::new().set(Client::name, "New Client"),
        )
    })
    .await;
    check("L2138", &sql.statements.len());
}

/// `josh.posts << Post.new(..)` on a new author: loaded, size 1.
#[tokio::test]
async fn associations__test_push_does_not_lose_additions_to_new_record() {
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    let josh = Graph::create(Author::new().set(Author::name, "Josh")).has_many(
        Author::posts,
        Post::new()
            .set(Post::title, "New on Edge")
            .set(Post::body, "More cool stuff!"),
    );
    // Loaded: the target is there without a statement.
    let (target, sql) = capture(josh.load_target(Author::posts).on(&tx)).await;
    let size = target.unwrap().len();
    check(
        "L544",
        &(sql.statements.is_empty() && size == josh.attached(Author::posts)),
    );
    check("L545", &josh.attached(Author::posts));
}

/// `josh.posts.append(Post.new(..))`: the same.
#[tokio::test]
async fn associations__test_append_behaves_like_push() {
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    let josh = Graph::create(Author::new().set(Author::name, "Josh")).has_many(
        Author::posts,
        Post::new()
            .set(Post::title, "New on Edge")
            .set(Post::body, "More cool stuff!"),
    );
    // Loaded: the target is there without a statement.
    let (target, sql) = capture(josh.load_target(Author::posts).on(&tx)).await;
    let size = target.unwrap().len();
    check(
        "L551",
        &(sql.statements.is_empty() && size == josh.attached(Author::posts)),
    );
    check("L552", &josh.attached(Author::posts));
}

// ---- the inverse is set on `human.interests.find(..)` (D1104) ---------------------------------

const INVERSE_FIXTURES: &[&str] = &["humans", "faces", "interests"];

/// `human.interests.find(interest.id)`: the child answers `human` from the record it was read
/// through, so `child.association(:human).loaded?` holds.
#[tokio::test]
async fn associations__inverse_associations__test_find_on_child_instance_with_id_should_set_inverse_instances(
) {
    let cx = Cx::new(INVERSE_FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let interest = Interest::new()
        .set(Interest::human_id, human.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let child = human
        .related(Human::interests)
        .find(interest.id)
        .on(&tx)
        .await
        .unwrap();
    let (held, sql) = capture(async { child.human().map(|h| h.id) }).await;
    check(
        "L616",
        &(held == Some(human.id) && sql.statements.is_empty()),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_find_on_child_instances_with_ids_should_set_inverse_instances(
) {
    let cx = Cx::new(INVERSE_FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let mut ids = Vec::new();
    for _ in 0..2 {
        ids.push(
            Interest::new()
                .set(Interest::human_id, human.id)
                .create()
                .on(&tx)
                .await
                .unwrap()
                .id,
        );
    }
    let children = human
        .related(Human::interests)
        .find_many(ids)
        .on(&tx)
        .await
        .unwrap();
    if children.len() != 2 {
        panic!("the human holds two children");
    }
    for child in &children {
        let (held, sql) = capture(async { child.human().map(|h| h.id) }).await;
        check(
            "L625",
            &(held == Some(human.id) && sql.statements.is_empty()),
        );
    }
}

// ---- join_model_test.rb -----------------------------------------------------------------------

const JOIN_FIXTURES: &[&str] = &[
    "posts",
    "authors",
    "author_addresses",
    "categories",
    "categorizations",
    "comments",
    "tags",
    "taggings",
    "items",
    "ratings",
];

/// `posts(:thinking).authors_using_custom_pk.order("authors.id")`: the source is a `has_many` of
/// the join model keyed `foreign_key: :id, primary_key: :category_id` (D1107).
#[tokio::test]
async fn associations__join_model__test_has_many_through_with_custom_primary_key_on_has_many_source(
) {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let post = CrPost::query()
        .filter(CrPost::title.eq("So I was thinking"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let authors = post
        .related(CrPost::authors_using_custom_pk)
        .order(loco_orm_conformance::ar::assoc::t4::Author::id)
        .all()
        .on(&tx)
        .await;
    check("L329", &relation("Author", &authors));
}

/// `Preloader.new(records: [Post.new(author: a), Post.new], associations: :author).call`: loading the target of a new
/// post sends nothing. The first post keeps the author it was given, the second has none.
#[tokio::test]
async fn associations__test_preload_with_unpersisted_records_no_ops() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let with_author =
        Graph::create(Post::new()).belongs_to(Post::author, Author::new().set(Author::name, "A"));
    let without_author = Graph::create(Post::new());
    let ((held, missing), sql) = Box::pin(capture(async {
        let held = with_author.load_target(Post::author).on(&tx).await.unwrap();
        let missing = without_author.load_target(Post::author).on(&tx).await;
        (held, missing.unwrap())
    }))
    .await;
    // `assert_same author, new_post_with_author.author`: the target is the one record that was attached.
    let names: Vec<_> = held.built.iter().map(|a| a.get(Author::name)).collect();
    check(
        "L1444/1:assert",
        &(held.len() == 1 && names == [Some("A".to_owned())]),
    );
    check(
        "L1444/2:assert_nil",
        &(!missing.is_empty()).then_some(missing.len()),
    );
    check("L1444/5:assert_equal", &sql.statements.len());
}
