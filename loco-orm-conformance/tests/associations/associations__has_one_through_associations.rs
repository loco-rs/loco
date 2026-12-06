//! `associations/has_one_through_associations_test.rb`.
//!
//! `has_one … through` is `related(..).first(..)`; `includes` is `.with(..)`. Rails counts a
//! through preload as three statements (owners, join rows, targets); loco-orm loads one
//! relation in one statement joined back along the links (D95), so the
//! `assert_queries_count(3)` half of the eager rows is not compared. `assert_no_queries`
//! reading a preloaded relation is the accessor on the loaded row, which cannot send one.
//!
//! The rows that go through `current_membership` (`has_one :current_membership` is an STI
//! subclass, `type = 1`) or carry a lambda on the association (`favorite_club`, `hairy_club`,
//! `general_club`) need a condition on the relation itself: GAPS-PP `association-scope`.
use crate::common::gap;
use loco_orm_conformance::ar::assoc::t1::{
    Club, Dashboard, Member, MemberDetail, MemberType, Minivan, Organization,
};
use loco_orm_conformance::prelude::*;

/// `fixtures :member_types, :members, :clubs, :memberships, :sponsors, :organizations,
/// :minivans, :dashboards, :speedometers, :authors, :author_addresses, :posts, :comments,
/// :categories, :essays, :owners` (`has_one_through_associations_test.rb:27`).
const FIXTURES: &[&str] = &[
    "member_types",
    "members",
    "clubs",
    "memberships",
    "sponsors",
    "organizations",
    "minivans",
    "dashboards",
    "speedometers",
    "authors",
    "author_addresses",
    "posts",
    "comments",
    "categories",
    "essays",
    "owners",
];

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_has_one() {
    // `has_one :club, through: :current_membership`: `current_membership` is `type = 1`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_executes_limited_query() {
    // `general_club`: a scope on the through (`left_joins(:category).where(...)`) and `type = 1`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_polymorphic() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Member::find(1, &tx).await.unwrap();
    let club = member
        .related(Member::sponsor_club)
        .first(&tx)
        .await
        .unwrap();
    check("L166", &club);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_eager_loading() {
    // `has_one :club, through: :current_membership` (STI).
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_eager_loading_through_polymorphic(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let members = Member::query()
        .filter(Member::name.eq("Groucho Marx"))
        .with(Member::sponsor_club)
        .all(&tx)
        .await
        .unwrap();
    check("L181", &members.len());
    check("L182#1", &members[0].sponsor_club());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_conditions_eager_loading(
) {
    // `favorite_club` / `hairy_club`: `has_one .. -> { where .. }, through: :membership`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_polymorphic_with_source_type(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = Club::find(828_473_226, &tx).await.unwrap();
    let member = club
        .related(Club::sponsored_member)
        .first(&tx)
        .await
        .unwrap();
    check("L198", &member);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_eager_has_one_through_polymorphic_with_source_type(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let clubs = Club::query()
        .filter(Club::name.eq("Moustache and Eyebrow Fancier Club"))
        .with(Club::sponsored_member)
        .all(&tx)
        .await
        .unwrap();
    // Only the eyebrow fanciers club has a sponsored_member.
    check("L204#1", &clubs[0].sponsored_member());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_preloading_has_one_through_on_belongs_to()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    MemberDetail::query()
        .all_rows()
        .delete_all(&tx)
        .await
        .unwrap();
    let member = Member::find(1, &tx).await.unwrap();
    let member_type = member
        .related(Member::member_type)
        .first(&tx)
        .await
        .unwrap();
    check("L292", &member_type);
    let nsa = Organization::query()
        .filter(Organization::name.eq("No Such Agency"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `@member.member_detail = MemberDetail.new` and `@member.organization = nsa`.
    MemberDetail::new()
        .member_id(member.id)
        .organization_id(nsa.id)
        .create(&tx)
        .await
        .unwrap();
    // The `assert_queries_count(3)` is not compared (see the file header).
    let details = MemberDetail::query()
        .with(MemberDetail::member_type)
        .all(&tx)
        .await
        .unwrap();
    let loaded: Option<&MemberType> = details[0].member_type();
    check("L301", &loaded.is_some());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_value_is_properly_quoted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let minivan = Minivan::find("m1", &tx).await.unwrap();
    let dashboard: Option<Dashboard> = minivan
        .related(Minivan::dashboard)
        .first(&tx)
        .await
        .unwrap();
    check("L343", &dashboard);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_polymorphic_with_primary_key_option(
) {
    // `has_one :essay, primary_key: :name, as: :writer`: the key is another column, not the key.
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_primary_key_option()
{
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_loading_cpk_association_with_unpersisted_owner(
) {
    // `Cpk::Order` / `Cpk::BookWithOrderAgreements`: composite primary keys.
    if gap("persistence-composite-key") {
        return;
    }
}

// ---- through writers (W2, D122) ---------------------------------------------------------------
// `member.organization = org` is `member.assoc(MemberRow::organization).set(..)`: the join row
// (`member_details`) is retargeted, so its other columns stay. `assert_difference` and
// `assert_includes @organization.members` record a count and a relation with its SQL text, so
// they have no key and are not asserted here.

#[tokio::test]
async fn associations__has_one_through_associations__test_assigning_to_has_one_through_preserves_decorated_join_record(
) {
    use loco_orm_conformance::ar::assoc::w2::*;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = MemberRow::find(1, &tx).await.unwrap();
    let nsa = OrgRow::query()
        .filter(OrgRow::name.eq("No Such Agency"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    member
        .assoc(MemberRow::member_detail)
        .create(DetailRow::new().extra_data("Extra"), &tx)
        .await
        .unwrap();
    member
        .assoc(MemberRow::organization)
        .set(&nsa, &tx)
        .await
        .unwrap();
    check(
        "L262",
        &member
            .assoc(MemberRow::organization)
            .reload(&tx)
            .await
            .unwrap(),
    );
    let detail = member
        .related(MemberRow::member_detail)
        .first(&tx)
        .await
        .unwrap();
    check("L264", &detail.and_then(|d| d.extra_data));
}

#[tokio::test]
async fn associations__has_one_through_associations__test_reassigning_has_one_through() {
    use loco_orm_conformance::ar::assoc::w2::*;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = MemberRow::find(1, &tx).await.unwrap();
    let nsa = OrgRow::query()
        .filter(OrgRow::name.eq("No Such Agency"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let discordians = OrgRow::query()
        .filter(OrgRow::name.eq("Discordians"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    member
        .assoc(MemberRow::member_detail)
        .create(DetailRow::new().extra_data("Extra"), &tx)
        .await
        .unwrap();
    member
        .assoc(MemberRow::organization)
        .set(&nsa, &tx)
        .await
        .unwrap();
    check(
        "L276",
        &member
            .assoc(MemberRow::organization)
            .reload(&tx)
            .await
            .unwrap(),
    );
    let detail = member
        .related(MemberRow::member_detail)
        .first(&tx)
        .await
        .unwrap();
    check("L277", &detail.and_then(|d| d.extra_data));

    member
        .assoc(MemberRow::organization)
        .set(&discordians, &tx)
        .await
        .unwrap();
    check(
        "L284",
        &member
            .assoc(MemberRow::organization)
            .reload(&tx)
            .await
            .unwrap(),
    );
    let detail = member
        .related(MemberRow::member_detail)
        .first(&tx)
        .await
        .unwrap();
    check("L285", &detail.and_then(|d| d.extra_data));
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_creates_through_record(
) {
    if gap("sti-join-row") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_association_create_constructor_creates_through_record(
) {
    if gap("sti-join-row") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_builds_through_record_for_new(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_building_multiple_associations_builds_through_record(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_multiple_associations_creates_through_record(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_sets_both_parent_ids_for_new(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_replace_target_record() {
    if gap("sti-join-row") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_replacing_target_record_deletes_old_association(
) {
    if gap("sti-join-row") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_set_record_to_nil_should_delete_association(
) {
    if gap("sti-join-row") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_set_record_after_delete_association() {
    if gap("sti-join-row") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_assigning_association_correctly_assigns_target(
) {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_through_associations__test_assigning_has_one_through_belongs_to_with_new_record_owner(
) {
    if gap("association-writers-memory") {
        return;
    }
}
