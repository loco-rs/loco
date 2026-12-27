//! Unit DY (D240): the dirty-tracking rows of `belongs_to_associations_test.rb`.
//!
//! `book.order_changed?` is `book.change()…association_changed(CrBook::order)` (its link's
//! columns changed); `book.order_previously_changed?` is the same question of the `Saved` a
//! write answers. A record that was not just written has no `Saved`: a write that changes
//! nothing sends no statement and answers one with no changes.

use loco_orm_conformance::ar::assoc::Client;
use loco_orm_conformance::ar::cr::{CrBook, CrOrder};
use loco_orm_conformance::ar::dy::{DyFirmCompany, DyNode};
use loco_orm_conformance::oracle::{check_held, check_pair_equal, unchecked};
use loco_orm_conformance::prelude::*;

/// `fixtures :accounts, :companies`.
const FIXTURES: &[&str] = &["accounts", "companies"];

#[tokio::test]
async fn associations__belongs_to_associations__test_eager_loading_wont_mutate_owner_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.eager_load(:firm_with_basic_id).first`: the foreign key was loaded, not assigned.
    let eager = Client::query()
        .order(Client::id)
        .eager_load_as::<DyFirmCompany, _, _>(Client::firm_with_basic_id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let owner: Client = Clone::clone(&*eager);
    let stored = Client::find(owner.id).on(&tx).await.unwrap();
    check_held("L89#0", &["refute_predicate"], owner == stored);
    check(
        "L89#0",
        &!owner.change().will_save_change_to(Client::firm_id),
    );
    // `Client.preload(:firm_with_basic_id).first`.
    let preloaded = Client::query()
        .order(Client::id)
        .includes(Client::firm_with_basic_id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let owner: Client = Clone::clone(&*preloaded);
    let stored = Client::find(owner.id).on(&tx).await.unwrap();
    check_held("L92#0", &["refute_predicate"], owner == stored);
    check(
        "L92#0",
        &!owner.change().will_save_change_to(Client::firm_id),
    );
}

/// `fixtures :nodes`.
const NODES: &[&str] = &["nodes"];

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_change_from_persisted_record_to_new_record(
) {
    use loco_orm_conformance::fixtures::nodes::CHILD_ONE_OF_A;
    let cx = Cx::new(NODES).await;
    let tx = cx.tx().await;
    let node = DyNode::query()
        .filter(DyNode::id.eq(Id::new(CHILD_ONE_OF_A)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    // `assert_not_nil node.parent`.
    let old_parent = DyNode::find(node.parent_id.unwrap()).on(&tx).await.unwrap();
    check("L1708", &old_parent);
    check(
        "L1709",
        &node.clone().change().association_changed(DyNode::parent),
    );
    let untouched = node.clone().change().update_saved().on(&tx).await.unwrap();
    check(
        "L1710",
        &untouched.association_previously_changed(DyNode::parent),
    );
    // `node.parent = Node.new(..)`: nothing is written until the save.
    let graph = Graph::update(node.clone().change()).belongs_to(
        DyNode::parent,
        DyNode::new().set(DyNode::name, "Child three"),
    );
    check("L1713", &graph.association_changed(DyNode::parent));
    unchecked(
        "L1714",
        &["refute"],
        "`_previously_changed` is asked of what a save answered, and this change is not saved",
    );
    let saved = graph.save_saved().on(&tx).await.unwrap();
    check(
        "L1717",
        &(*saved)
            .clone()
            .change()
            .association_changed(DyNode::parent),
    );
    check(
        "L1718",
        &saved.association_previously_changed(DyNode::parent),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_change_from_nil_to_new_record() {
    use loco_orm_conformance::fixtures::nodes::GRANDPARENT;
    let cx = Cx::new(NODES).await;
    let tx = cx.tx().await;
    let node = DyNode::query()
        .filter(DyNode::id.eq(Id::new(GRANDPARENT)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    check("L1753", &node.parent_id);
    // Rails answers `nil` here (`target_changed?` with a nil target); loco's `false` maps to `None`.
    check(
        "L1754",
        &node
            .clone()
            .change()
            .association_changed(DyNode::parent)
            .then_some(true),
    );
    let untouched = node.clone().change().update_saved().on(&tx).await.unwrap();
    check(
        "L1755",
        &untouched.association_previously_changed(DyNode::parent),
    );
    // `node.parent = Node.new(..)`.
    let graph = Graph::update(node.clone().change()).belongs_to(
        DyNode::parent,
        DyNode::new().set(DyNode::name, "Great-grandparent"),
    );
    check("L1758", &graph.association_changed(DyNode::parent));
    unchecked(
        "L1759",
        &["refute"],
        "`_previously_changed` is asked of what a save answered, and this change is not saved",
    );
    let saved = graph.save_saved().on(&tx).await.unwrap();
    check(
        "L1762",
        &(*saved)
            .clone()
            .change()
            .association_changed(DyNode::parent),
    );
    check(
        "L1763",
        &saved.association_previously_changed(DyNode::parent),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_polymorphic_changes() {
    use loco_orm_conformance::ar::assoc::py::{PyAuthor, PyComment, PyCommentAuthor, PyCompany};
    use loco_orm_conformance::fixtures::{
        authors::DAVID, comments::GREETINGS, companies::FIRST_FIRM,
    };
    let cx = Cx::new(&["comments", "authors", "companies"]).await;
    let tx = cx.tx().await;
    let comment = PyComment::find(Id::new(GREETINGS)).on(&tx).await.unwrap();
    // `assert_nil comment.author`: nothing is read, so the value is nil.
    check("L1768", &comment.author.is_some().then_some(true));
    check(
        "L1769",
        &comment.clone().change().morph_changed(PyComment::author),
    );
    let quiet = comment
        .clone()
        .change()
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L1770", &quiet.morph_previously_changed(PyComment::author));
    // `comment.author = authors(:david)`.
    let assigned = comment.clone().change().set(
        PyComment::author,
        Some(PyCommentAuthor::PyAuthor(Id::new(DAVID))),
    );
    check("L1773", &assigned.morph_changed(PyComment::author));
    let saved = assigned.update_saved().on(&tx).await.unwrap();
    check(
        "L1776",
        &(*saved).clone().change().morph_changed(PyComment::author),
    );
    check("L1777", &saved.morph_previously_changed(PyComment::author));
    // `companies(:first_firm)` has david's id: only the type column changes.
    let david = PyAuthor::find(Id::new(DAVID)).on(&tx).await.unwrap();
    let first_firm = PyCompany::find(Id::new(FIRST_FIRM)).on(&tx).await.unwrap();
    check_pair_equal("L1779", david.id.get(), first_firm.id.get());
    let record = saved.into_record();
    let moved = record.change().set(
        PyComment::author,
        Some(PyCommentAuthor::PyCompany(Id::new(FIRST_FIRM))),
    );
    check("L1782", &moved.morph_changed(PyComment::author));
    let saved = moved.update_saved().on(&tx).await.unwrap();
    check(
        "L1785",
        &(*saved).clone().change().morph_changed(PyComment::author),
    );
    check("L1786", &saved.morph_previously_changed(PyComment::author));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_change_for_composite_foreign_key_from_one_persisted_record_to_another(
) {
    let cx = Cx::new(&["cpk_books", "cpk_orders"]).await;
    let tx = cx.tx().await;
    let old_order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let new_order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 3)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(3))
        .set(CrBook::id, 4)
        .set(CrBook::order_id, Some(old_order.id))
        .set(CrBook::shop_id, Some(old_order.shop_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = book.reload().on(&tx).await.unwrap();
    // `book.order_changed?` and `book.order_previously_changed?` of a record just read.
    let untouched = book.clone().change();
    check("L1795", &untouched.association_changed(CrBook::order));
    let quiet = untouched.update_saved().on(&tx).await.unwrap();
    check(
        "L1796",
        &quiet.association_previously_changed(CrBook::order),
    );
    // `book.order = new_order`.
    let assigned = book
        .clone()
        .change()
        .set(CrBook::shop_id, Some(new_order.shop_id))
        .set(CrBook::order_id, Some(new_order.id));
    check("L1799", &assigned.association_changed(CrBook::order));
    unchecked(
        "L1800",
        &["refute"],
        "`_previously_changed` is asked of what a save answered, and this change is not saved",
    );
    // `book.save!`.
    let saved = assigned.update_saved().on(&tx).await.unwrap();
    check(
        "L1804",
        &saved.association_previously_changed(CrBook::order),
    );
    // `refute book.order_changed?` after the save: the stored record has nothing pending.
    check(
        "L1803",
        &saved
            .into_record()
            .change()
            .association_changed(CrBook::order),
    );
}
