//! Unit DY (D240): the dirty-tracking rows of `belongs_to_associations_test.rb`.
//!
//! `book.order_changed?` is `book.change()…association_changed(CrBook::order)` (its link's
//! columns changed); `book.order_previously_changed?` is the same question of the `Saved` a
//! write answers. A record that was not just written has no `Saved`: a write that changes
//! nothing sends no statement and answers one with no changes.

use crate::common::gap;
use loco_orm_conformance::ar::assoc::Client;
use loco_orm_conformance::ar::cr::{CrBook, CrOrder};
use loco_orm_conformance::ar::dy::DyFirmCompany;
use loco_orm_conformance::prelude::*;

/// `fixtures :accounts, :companies`.
const FIXTURES: &[&str] = &["accounts", "companies"];

#[tokio::test]
async fn associations__belongs_to_associations__test_eager_loading_wont_mutate_owner_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.eager_load(:firm_with_basic_id).first`: the foreign key was loaded, not assigned.
    let eager = Client::query()
        .order_by(Client::id)
        .eager_load_as::<DyFirmCompany, _, _>(Client::firm_with_basic_id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let owner: Client = Clone::clone(&*eager);
    check("L89", &!owner.change().will_save_change_to(Client::firm_id));
    // `Client.preload(:firm_with_basic_id).first`.
    let preloaded = Client::query()
        .order_by(Client::id)
        .with(Client::firm_with_basic_id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let owner: Client = Clone::clone(&*preloaded);
    check("L92", &!owner.change().will_save_change_to(Client::firm_id));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_change_from_persisted_record_to_new_record(
) {
    // `node.parent = Node.new(..)`; `node.save!` saves the new parent first: autosaving a new
    // `belongs_to` target is unit AU's (D209).
    if gap("autosave") {
        return;
    }
    unreachable!("known gap: autosave");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_change_from_nil_to_new_record() {
    if gap("autosave") {
        return;
    }
    unreachable!("known gap: autosave");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_polymorphic_changes() {
    // `comment.author = authors(:david)` then `companies(:first_firm)` (the same id, another
    // type): a `#[morph_to]` field is a value, not a relation `association_changed` can name
    // (unit DT's polymorphic remainders, D235).
    if gap("polymorphic") {
        return;
    }
    unreachable!("known gap: polymorphic");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_tracking_change_for_composite_foreign_key_from_one_persisted_record_to_another(
) {
    let cx = Cx::new(&["cpk_books", "cpk_orders"]).await;
    let tx = cx.tx().await;
    let old_order = CrOrder::new().shop_id(1).id(2).create(&tx).await.unwrap();
    let new_order = CrOrder::new().shop_id(1).id(3).create(&tx).await.unwrap();
    let book = CrBook::new()
        .author_id(Id::new(3))
        .id(4)
        .order_id(Some(i64::from(old_order.id)))
        .shop_id(Some(old_order.shop_id))
        .create(&tx)
        .await
        .unwrap();
    let book = book.reload(&tx).await.unwrap();
    // `book.order_changed?` and `book.order_previously_changed?` of a record just read.
    let untouched = book.clone().change();
    check("L1795", &untouched.association_changed(CrBook::order));
    let quiet = untouched.update_saved(&tx).await.unwrap();
    check(
        "L1796",
        &quiet.association_previously_changed(CrBook::order),
    );
    // `book.order = new_order`.
    let assigned = book
        .clone()
        .change()
        .shop_id(Some(new_order.shop_id))
        .order_id(Some(i64::from(new_order.id)));
    check("L1799", &assigned.association_changed(CrBook::order));
    check(
        "L1800",
        &quiet.association_previously_changed(CrBook::order),
    );
    // `book.save!`.
    let saved = assigned.update_saved(&tx).await.unwrap();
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

// Rails' `belongs_to required: true` re-reads the parent when the foreign key changed or is nil
// and skips the `SELECT` when it did not (`belongs_to_required_validates_foreign_key`).
// loco-orm's required `belongs_to` is a `NOT NULL` key and sends no existence `SELECT`
// (`belongs-to-required-fk`, `GAPS-PP.md`).

#[tokio::test]
async fn associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_changed_or_nil(
) {
    if gap("belongs-to-required-fk") {
        return;
    }
    unreachable!("known gap: belongs-to-required-fk");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_skips_parent_presence_check_if_parent_has_not_changed(
) {
    if gap("belongs-to-required-fk") {
        return;
    }
    unreachable!("known gap: belongs-to-required-fk");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_skips_parent_presence_check_for_composite_foreign_key_if_parent_has_not_changed(
) {
    if gap("belongs-to-required-fk") {
        return;
    }
    unreachable!("known gap: belongs-to-required-fk");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_changes(
) {
    if gap("belongs-to-required-fk") {
        return;
    }
    unreachable!("known gap: belongs-to-required-fk");
}

// ---- eager_load over a through, and `joins` with `includes` -----------------------------

use loco_orm_conformance::ar::assoc::f1;
use loco_orm_conformance::ar::assoc::t1::{Club, Member, Sponsor};
use loco_orm_conformance::ar::na::{Club as NaClub, Member as Na};
use loco_orm_conformance::fixtures::clubs;

/// `fixtures :members, :clubs, :memberships, :sponsors, ...` (`has_one_through_associations_test.rb:27`).
const THROUGH_FIXTURES: &[&str] = &[
    "member_types",
    "members",
    "clubs",
    "memberships",
    "sponsors",
    "categories",
];

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_nonpreload_eagerloading()
{
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    // `includes: :club, where: ["members.name = ?", "Groucho Marx"], order: "clubs.name"` is one
    // statement that joins the club (`eager_load`).
    let (members, sql) = capture(
        Na::query()
            .filter(Na::name.eq("Groucho Marx"))
            .eager_load(Na::club)
            .order_by(NaClub::name)
            .all(&tx),
    )
    .await;
    check("L208/1:assert_equal", &sql.statements.len());
    let members = members.unwrap();
    check("L211", &members.len());
    check("L212#1", &members[0].club());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_nonpreload_eager_loading_through_polymorphic(
) {
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let (members, sql) = capture(
        Member::query()
            .filter(Member::name.eq("Groucho Marx"))
            .eager_load(Member::sponsor_club)
            .order_by(Club::name)
            .all(&tx),
    )
    .await;
    check("L216/1:assert_equal", &sql.statements.len());
    let members = members.unwrap();
    check("L219", &members.len());
    check("L220#1", &members[0].sponsor_club());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_nonpreload_eager_loading_through_polymorphic_with_more_than_one_through_record(
) {
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    // `Sponsor.new(sponsor_club: clubs(:outrageous_club), sponsorable: members(:groucho)).save!`.
    let groucho = Member::query()
        .filter(Member::name.eq("Groucho Marx"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    Sponsor::new()
        .club_id(Some(Id::new(clubs::OUTRAGEOUS_CLUB)))
        .sponsorable(groucho.id)
        .create(&tx)
        .await
        .unwrap();
    let (members, sql) = capture(
        Member::query()
            .filter(Member::name.eq("Groucho Marx"))
            .eager_load(Member::sponsor_club)
            .order_by(Club::name.desc())
            .all(&tx),
    )
    .await;
    check("L225/1:assert_equal", &sql.statements.len());
    let members = members.unwrap();
    check("L228", &members.len());
    check("L229#1", &members[0].sponsor_club());
    check("L230", &members[0].sponsor_club());
}

#[tokio::test]
async fn associations__eager__test_joins_with_includes_should_preload_via_joins() {
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).joins(:comments).order("posts.id desc")`: one statement.
    let (posts, sql) = capture(
        f1::Post::query()
            .join(f1::Post::comments)
            .eager_load(f1::Post::comments)
            .order_by(f1::Post::id.desc())
            .all(&tx),
    )
    .await;
    check("L1358/1:assert_equal", &sql.statements.len());
    let post = posts.unwrap().into_iter().next().unwrap();
    // `post.comments.to_a.count` with no query.
    check("L1360/0:refute_equal", &post.comments().len());
}

// ---- reflection over query constraints --------------------------------------------------

use loco_orm::{foreign_key_columns, RelColumn, RelationInfo};
use loco_orm_conformance::ar::dy::DyComment;

#[tokio::test]
#[allow(unused_variables)]
async fn reflection__test_belongs_to_reflection_with_query_constraints_infers_correct_foreign_key()
{
    let cx = Cx::new(&[]).await;
    // `Sharded::Comment.reflect_on_association(:blog).foreign_key`: one column.
    check(
        "L696",
        &RelationInfo::describe(DyComment::blog)
            .foreign_key
            .map(RelColumn::name),
    );
    // `:blog_post`'s foreign key is the pair `["blog_id", "blog_post_id"]`.
    check("L697", &foreign_key_columns(DyComment::blog_post));
}
