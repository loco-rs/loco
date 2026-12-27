//! `associations/has_one_through_associations_test.rb`.
//!
//! `has_one … through` is `related(..).first(..)`; `includes` is `.includes(..)`. Rails counts a
//! through preload as three statements (owners, join rows, targets); loco-orm loads one
//! relation in one statement joined back along the links (D95), so the
//! eager rows assert loco-orm's own count of one where Rails asserts three. `assert_no_queries`
//! reading a preloaded relation is the accessor on the loaded row, which cannot send one.
//!
//! The rows that go through `current_membership` (`has_one :current_membership` is an STI
//! subclass, `type = 1`) or carry a lambda on the association (`favorite_club`, `hairy_club`,
//! `general_club`) need a condition on the relation itself: GAPS-PP `association-scope`.
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::t1::Member as TMember;
use loco_orm_conformance::ar::assoc::t1::{
    Club, Dashboard, Member, MemberDetail, MemberType, Minivan, Organization,
};
use loco_orm_conformance::ar::assoc::t4::{Category, Owner};
use loco_orm_conformance::ar::cr::{CrOrder, CrOrderAgreement};
use loco_orm_conformance::ar::kq::KqBookWithOrderAgreements;
use loco_orm_conformance::ar::na::{
    Author as NaAuthor, Club as NaClub, Member as Na, Membership as NaMembership,
};
use loco_orm_conformance::fixtures::{clubs, memberships};
use loco_orm_conformance::oracle::{check_member, unchecked};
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::find(1).on(&tx).await.unwrap();
    check(
        "L38",
        &member.related(Na::club).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_executes_limited_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::find(1).on(&tx).await.unwrap();
    let (club, sql) = capture(member.related(Na::general_club).first().on(&tx)).await;
    check("L43/0:assert_equal", &club.unwrap());
    check_match("L43", &sql.statements.join("\n"), "LIMIT");
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_polymorphic() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Member::find(1).on(&tx).await.unwrap();
    let club = member
        .related(Member::sponsor_club)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L166", &club);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_eager_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (members, sql) = capture(
        Na::query()
            .filter(Na::name.eq("Groucho Marx"))
            .includes(Na::club)
            .all()
            .on(&tx),
    )
    .await;
    let members = members.unwrap();
    check("L170", &sql.statements.len());
    check("L173", &members.len());
    let (club, sql) = capture(async { members[0].club() }).await;
    check("L174#0", &sql.statements.len());
    check("L174#1", &club);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_eager_loading_through_polymorphic(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let members = Member::query()
        .filter(Member::name.eq("Groucho Marx"))
        .includes(Member::sponsor_club)
        .all()
        .on(&tx)
        .await
        .unwrap();
    unchecked(
        "L178",
        &["assert_queries_count"],
        "a `through` preload is one joined statement, not one per link (D95)",
    );
    check("L181", &members.len());
    let (club, sql) = capture(async { members[0].sponsor_club() }).await;
    check("L182#0", &sql.statements.len());
    check("L182#1", &club);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_conditions_eager_loading(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // conditions on the through table
    let groucho = Na::find(1).on(&tx).await.unwrap().id;
    let favorite = |tx| async move {
        let member = Na::query()
            .filter(Na::id.eq(groucho))
            .includes(Na::favorite_club)
            .first()
            .on(tx)
            .await
            .unwrap()
            .unwrap();
        member.favorite_club().cloned()
    };
    check("L187", &favorite(&tx).await);
    NaMembership::find(memberships::MEMBERSHIP_OF_FAVORITE_CLUB)
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(NaMembership::favorite, false)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L189", &favorite(&tx).await);

    // conditions on the source table
    let hairy = |tx| async move {
        let member = Na::query()
            .filter(Na::id.eq(groucho))
            .includes(Na::hairy_club)
            .first()
            .on(tx)
            .await
            .unwrap()
            .unwrap();
        member.hairy_club().cloned()
    };
    check("L192", &hairy(&tx).await);
    NaClub::find(clubs::MOUSTACHE_CLUB)
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(NaClub::name, "Association of Clean-Shaven Persons")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L194", &hairy(&tx).await);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_polymorphic_with_source_type(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = Club::find(828_473_226).on(&tx).await.unwrap();
    let member = club
        .related(Club::sponsored_member)
        .first()
        .on(&tx)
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
        .includes(Club::sponsored_member)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Only the eyebrow fanciers club has a sponsored_member.
    let (member, sql) = capture(async { clubs[0].sponsored_member() }).await;
    check("L204#0", &sql.statements.len());
    check("L204#1", &member);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_preloading_has_one_through_on_belongs_to()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    MemberDetail::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let member = Member::find(1).on(&tx).await.unwrap();
    let member_type = member
        .related(Member::member_type)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L292", &member_type);
    let nsa = Organization::query()
        .filter(Organization::name.eq("No Such Agency"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `@member.member_detail = MemberDetail.new` and `@member.organization = nsa`.
    let detail = member
        .assoc(Member::member_detail)
        .set_new(MemberDetail::new())
        .on(&tx)
        .await
        .unwrap();
    detail
        .assoc(MemberDetail::organization)
        .set(&nsa)
        .on(&tx)
        .await
        .unwrap();
    let (details, sql) = capture(
        MemberDetail::query()
            .includes(MemberDetail::member_type)
            .all()
            .on(&tx),
    )
    .await;
    let details = details.unwrap();
    check("L297", &sql.statements.len());
    let (loaded, sql) = capture(async { details[0].member_type() }).await;
    let loaded: Option<&MemberType> = loaded;
    check("L301", &loaded.is_some());
    check("L302", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_value_is_properly_quoted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let minivan = Minivan::find("m1").on(&tx).await.unwrap();
    let dashboard: Option<Dashboard> = minivan
        .related(Minivan::dashboard)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L343", &dashboard);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_polymorphic_with_primary_key_option(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = NaAuthor::find(1).on(&tx).await.unwrap();
    let general = Category::query()
        .filter(Category::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L349",
        &david
            .related(NaAuthor::essay_category)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    let by_category = NaAuthor::query()
        .joins(NaAuthor::essay_category)
        .filter(Category::id.eq(general.id))
        .order(NaAuthor::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L352", &by_category);
    check(
        "L354",
        &david
            .related(NaAuthor::essay_owner)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    let by_owner = NaAuthor::query()
        .joins(NaAuthor::essay_owner)
        .filter(Owner::name.eq("blackbeard"))
        .order(NaAuthor::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L357", &by_owner);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_primary_key_option()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = NaAuthor::find(1).on(&tx).await.unwrap();
    let general = Category::query()
        .filter(Category::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L361",
        &david
            .related(NaAuthor::essay_category_2)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    let by_category = NaAuthor::query()
        .joins(NaAuthor::essay_category_2)
        .filter(Category::id.eq(general.id))
        .order(NaAuthor::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L364", &by_category);
}

// ---- through writers (W2, D122) ---------------------------------------------------------------
// `member.organization = org` is `member.assoc(MemberRow::organization).set(..)`: the join row
// (`member_details`) is retargeted, so its other columns stay.

#[tokio::test]
async fn associations__has_one_through_associations__test_assigning_to_has_one_through_preserves_decorated_join_record(
) {
    use loco_orm_conformance::ar::assoc::w2::*;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = MemberRow::find(1).on(&tx).await.unwrap();
    let nsa = OrgRow::query()
        .filter(OrgRow::name.eq("No Such Agency"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = DetailRow::query().count().on(&tx).await.unwrap();
    member
        .assoc(MemberRow::member_detail)
        .create(DetailRow::new().set(DetailRow::extra_data, "Extra"))
        .on(&tx)
        .await
        .unwrap();
    member
        .assoc(MemberRow::organization)
        .set(&nsa)
        .on(&tx)
        .await
        .unwrap();
    let after = DetailRow::query().count().on(&tx).await.unwrap();
    check("L257", &(after - before));
    check(
        "L262",
        &member
            .assoc(MemberRow::organization)
            .reload()
            .on(&tx)
            .await
            .unwrap(),
    );
    let members = nsa.related(OrgRow::members).all().on(&tx).await.unwrap();
    let members: Vec<_> = members
        .iter()
        .map(loco_orm_conformance::ser::record)
        .collect();
    check_member("L263", &members);
    let detail = member
        .related(MemberRow::member_detail)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L264", &detail.and_then(|d| d.extra_data));
}

#[tokio::test]
async fn associations__has_one_through_associations__test_reassigning_has_one_through() {
    use loco_orm_conformance::ar::assoc::w2::*;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = MemberRow::find(1).on(&tx).await.unwrap();
    let nsa = OrgRow::query()
        .filter(OrgRow::name.eq("No Such Agency"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let discordians = OrgRow::query()
        .filter(OrgRow::name.eq("Discordians"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = DetailRow::query().count().on(&tx).await.unwrap();
    member
        .assoc(MemberRow::member_detail)
        .create(DetailRow::new().set(DetailRow::extra_data, "Extra"))
        .on(&tx)
        .await
        .unwrap();
    member
        .assoc(MemberRow::organization)
        .set(&nsa)
        .on(&tx)
        .await
        .unwrap();
    let after = DetailRow::query().count().on(&tx).await.unwrap();
    check("L271", &(after - before));
    check(
        "L276",
        &member
            .assoc(MemberRow::organization)
            .reload()
            .on(&tx)
            .await
            .unwrap(),
    );
    let detail = member
        .related(MemberRow::member_detail)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L277", &detail.and_then(|d| d.extra_data));
    let members = nsa.related(OrgRow::members).all().on(&tx).await.unwrap();
    let members: Vec<_> = members
        .iter()
        .map(loco_orm_conformance::ser::record)
        .collect();
    check_member("L278", &members);
    let members = discordians
        .related(OrgRow::members)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L279",
        &["refute_includes"],
        members.iter().all(|m| m.id != member.id),
    );

    let before = DetailRow::query().count().on(&tx).await.unwrap();

    member
        .assoc(MemberRow::organization)
        .set(&discordians)
        .on(&tx)
        .await
        .unwrap();
    let after = DetailRow::query().count().on(&tx).await.unwrap();
    check("L281", &(after - before));
    check(
        "L284",
        &member
            .assoc(MemberRow::organization)
            .reload()
            .on(&tx)
            .await
            .unwrap(),
    );
    let detail = member
        .related(MemberRow::member_detail)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L285", &detail.and_then(|d| d.extra_data));
    let members = nsa.related(OrgRow::members).all().on(&tx).await.unwrap();
    check_held(
        "L286",
        &["refute_includes"],
        members.iter().all(|m| m.id != member.id),
    );
    let members = discordians
        .related(OrgRow::members)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let members: Vec<_> = members
        .iter()
        .map(loco_orm_conformance::ser::record)
        .collect();
    check_member("L287", &members);
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_creates_through_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::new()
        .set(Na::name, "Chris")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let club = NaClub::new()
        .set(NaClub::name, "LRUG")
        .create()
        .on(&tx)
        .await
        .unwrap();
    member.assoc(Na::club).set(&club).on(&tx).await.unwrap();
    check(
        "L51",
        &member
            .related(Na::current_membership)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L52",
        &member.related(Na::club).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_replace_target_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::find(1).on(&tx).await.unwrap();
    let marx = NaClub::new()
        .set(NaClub::name, "Marx Bros")
        .create()
        .on(&tx)
        .await
        .unwrap();
    member.assoc(Na::club).set(&marx).on(&tx).await.unwrap();
    let member = Na::find(1).on(&tx).await.unwrap();
    check(
        "L140",
        &member.related(Na::club).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_replacing_target_record_deletes_old_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::find(1).on(&tx).await.unwrap();
    let before = NaMembership::query().count().on(&tx).await.unwrap();
    let bananarama = NaClub::new()
        .set(NaClub::name, "Bananarama")
        .create()
        .on(&tx)
        .await
        .unwrap();
    member
        .assoc(Na::club)
        .set(&bananarama)
        .on(&tx)
        .await
        .unwrap();
    let after = NaMembership::query().count().on(&tx).await.unwrap();
    check("L144", &(after - before));
}

#[tokio::test]
async fn associations__has_one_through_associations__test_set_record_to_nil_should_delete_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::find(1).on(&tx).await.unwrap();
    member.assoc(Na::club).clear().on(&tx).await.unwrap();
    let member = Na::find(1).on(&tx).await.unwrap();
    check(
        "L154",
        &member
            .related(Na::current_membership)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L155",
        &member.related(Na::club).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_set_record_after_delete_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::find(1).on(&tx).await.unwrap();
    member.assoc(Na::club).clear().on(&tx).await.unwrap();
    let moustache = NaClub::find(clubs::MOUSTACHE_CLUB).on(&tx).await.unwrap();
    member
        .assoc(Na::club)
        .set(&moustache)
        .on(&tx)
        .await
        .unwrap();
    let member = Na::find(1).on(&tx).await.unwrap();
    check(
        "L162",
        &member.related(Na::club).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_assigning_association_correctly_assigns_target(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::new()
        .set(Na::name, "Chris")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let club = NaClub::new()
        .set(NaClub::name, "LRUG")
        .create()
        .on(&tx)
        .await
        .unwrap();
    member.assoc(Na::club).set(&club).on(&tx).await.unwrap();
    check(
        "L240",
        &member.related(Na::club).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_multiple_associations_creates_through_record(
) {
    use loco_orm_conformance::ar::assoc::xi::{XiMember, XiMemberDetail, XiMemberType};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member_type = XiMemberType::new().create().on(&tx).await.unwrap();
    let member = XiMember::new().create().on(&tx).await.unwrap();
    let new_record = async |detail: XiMemberDetail| {
        let made = detail.related(XiMemberDetail::member).exists();
        !made.on(&tx).await.unwrap()
    };
    // `MemberDetail.create!(member_type: member_type)` creates the member it goes through.
    let one = Graph::create(XiMemberDetail::new())
        .through_parent(XiMemberDetail::member_type, Graph::of(&member_type));
    let one = one.save().on(&tx).await.unwrap();
    check("L117", &!new_record(one).await);
    // `MemberDetail.create!(member_type: member_type, admittable: member)`.
    let two = Graph::create(XiMemberDetail::new())
        .through_parent(XiMemberDetail::member_type, Graph::of(&member_type))
        .through_parent(XiMemberDetail::admittable, Graph::of(&member));
    let two = two.save().on(&tx).await.unwrap();
    check("L119", &!new_record(two).await);
}

// ---- unit DT (D235): `includes` that Rails reads through the JOIN ("force fallback") -----------
//
// `order: "clubs.name"` names the joined table, so Rails drops the preload for one JOINed
// statement. So does an `order` on raw text here.

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_nonpreload_eagerloading()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (members, sql) = capture(
        Na::query()
            .filter(Na::name.eq("Groucho Marx"))
            .includes(Na::club)
            .order(raw_expr::<String>("clubs.name"))
            .all()
            .on(&tx),
    )
    .await;
    check("L208", &sql.statements.len());
    let members = members.unwrap();
    check("L211", &members.len());
    let (club, sql) = capture(async { members[0].club() }).await;
    check("L212#0", &sql.statements.len());
    check("L212#1", &club);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_nonpreload_eager_loading_through_polymorphic(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (members, sql) = capture(
        Member::query()
            .filter(Member::name.eq("Groucho Marx"))
            .includes(Member::sponsor_club)
            .order(raw_expr::<String>("clubs.name"))
            .all()
            .on(&tx),
    )
    .await;
    check("L216", &sql.statements.len());
    let members = members.unwrap();
    check("L219", &members.len());
    let (club, sql) = capture(async { members[0].sponsor_club() }).await;
    check("L220#0", &sql.statements.len());
    check("L220#1", &club);
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_nonpreload_eager_loading_through_polymorphic_with_more_than_one_through_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::query()
        .filter(Member::name.eq("Groucho Marx"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    loco_orm_conformance::ar::assoc::t1::Sponsor::new()
        .set(
            loco_orm_conformance::ar::assoc::t1::Sponsor::club_id,
            Id::new(clubs::OUTRAGEOUS_CLUB),
        )
        .set(
            loco_orm_conformance::ar::assoc::t1::Sponsor::sponsorable,
            groucho.id,
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (members, sql) = capture(
        Member::query()
            .filter(Member::name.eq("Groucho Marx"))
            .includes(Member::sponsor_club)
            .order(raw_expr::<String>("clubs.name DESC"))
            .all()
            .on(&tx),
    )
    .await;
    check("L225", &sql.statements.len());
    let members = members.unwrap();
    check("L228", &members.len());
    let (club, sql) = capture(async { members[0].sponsor_club() }).await;
    check("L229#0", &sql.statements.len());
    check("L229#1", &club);
    check("L230", &members[0].sponsor_club());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_loading_cpk_association_with_unpersisted_owner(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::BookWithOrderAgreements.new(id: [1, 2], order: order)`
    let book = KqBookWithOrderAgreements::new()
        .set(KqBookWithOrderAgreements::author_id, 1)
        .set(KqBookWithOrderAgreements::id, 2)
        .set(KqBookWithOrderAgreements::order, &order);
    CrOrderAgreement::new()
        .set(CrOrderAgreement::id, Id::new(1))
        .set(CrOrderAgreement::order_id, Some(order.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert_equal(order_agreement, book.order_agreement)`: the has_one reads the first agreement.
    let held = book
        .related(KqBookWithOrderAgreements::order_agreement)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L467", &held);
}

// ---- unit XI (D2808): `member.club = club` on a member that is not saved ---------------------------------------------

/// `member.club = Club.new(name: "Da Club")`, then `save!`: the member, the club and the `current_membership` that links them
/// are written in one save, and the join row holds both keys (`:122`). Its `type` is what the scope of `current_membership` gives.
#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_sets_both_parent_ids_for_new(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Graph::create(Na::new().set(Na::name, "Sean Griffin"))
        .through_one(
            Na::club,
            NaClub::new().set(NaClub::name, "Da Club"),
            NaMembership::new(),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let club = NaClub::query()
        .filter(NaClub::name.eq("Da Club"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let join = member
        .related(Na::current_membership)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L130", &["assert"], member.id.get() > &0);
    check_held("L131", &["assert"], club.id.get() > &0);
    check("L132", &join.member_id);
    check("L133", &join.club_id);
}

/// `new_member.club = clubs(:moustache_club)`, then `save`: the club stays the one fixture, the join row is made (`:86`).
#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_builds_through_record_for_new(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let moustache = NaClub::find(clubs::MOUSTACHE_CLUB).on(&tx).await.unwrap();
    let member = Graph::create(Na::new().set(Na::name, "Jane")).through_one(
        Na::club,
        Graph::of(&moustache),
        NaMembership::new(),
    );
    // Before the save: the member holds a new membership, and the club through it.
    let memberships = member.targets(Na::current_membership);
    check_held("L89", &["assert"], memberships.len() == 1);
    check_held(
        "L90",
        &["assert_equal"],
        memberships[0].new_record() && member.includes(Na::club, &moustache),
    );
    check_held(
        "L91",
        &["assert_equal"],
        member.attached(Na::club) == 1 && member.includes(Na::club, &moustache),
    );
    let member = member.save().on(&tx).await;
    check_held("L92", &["assert"], member.is_ok());
    let club = member.unwrap().related(Na::club).first().on(&tx).await;
    check("L93", &club.unwrap());
}

/// `new_member.create_club` (a stored member): the club and the `current_membership` between them both exist afterwards (`:55`).
#[tokio::test]
async fn associations__has_one_through_associations__test_association_create_constructor_creates_through_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::new()
        .set(Na::name, "Chris")
        .create()
        .on(&tx)
        .await
        .unwrap();
    member
        .assoc(Na::club)
        .create(NaClub::new())
        .on(&tx)
        .await
        .unwrap();
    let join = member
        .related(Na::current_membership)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let club = member.related(Na::club).first().on(&tx).await.unwrap();
    check_held("L58", &["refute_nil"], join.is_some());
    check_held("L59", &["refute_nil"], club.is_some());
}

/// `new_member.build_club` / `association(:club).build`, then `save`: the club is built with its join row, neither saved until the
/// member is, then both are (`:62`, `:74`). The built pair is a graph; nothing is stored before `save`.
async fn built_club_then_saved(first: u32) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::new()
        .set(Na::name, "Chris")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = Graph::of(&member).through_one(Na::club, NaClub::new(), NaMembership::new());
    let memberships = graph.targets(Na::current_membership);
    check_held(&format!("L{first}"), &["assert"], memberships.len() == 1);
    let clubs = graph.targets(Na::club);
    let drafts = crate::common::drafts_of(&clubs, &NaClub::query().build(NaClub::new()), &tx).await;
    check(&format!("L{}", first + 1), &drafts.first());
    let new_club = clubs.iter().all(loco_orm::write::Attached::new_record);
    check(&format!("L{}", first + 2), &new_club);
    check(&format!("L{}", first + 3), &memberships[0].new_record());
    let saved = graph.save().on(&tx).await.is_ok();
    check(&format!("L{}", first + 4), &saved);
    let join = member
        .related(Na::current_membership)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let club = member.related(Na::club).first().on(&tx).await.unwrap();
    check(&format!("L{}", first + 5), &club.is_some());
    check(&format!("L{}", first + 6), &join.is_some());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_creating_association_builds_through_record(
) {
    built_club_then_saved(65).await;
}

#[tokio::test]
async fn associations__has_one_through_associations__test_association_build_constructor_builds_through_record(
) {
    built_club_then_saved(77).await;
}

/// `minivan.dashboard = dashboard` on a new minivan (a `has_one :dashboard, through: :speedometer` over a `belongs_to`): the minivan gets
/// a speedometer that belongs to the dashboard, so both read back the dashboard (`:410`, unit XI, D2808). The through record is a node of the graph:
/// the dashboard is first, then the speedometer with its key, then the minivan with the speedometer's.
#[tokio::test]
async fn associations__has_one_through_associations__test_assigning_has_one_through_belongs_to_with_new_record_owner(
) {
    use loco_orm_conformance::ar::assoc::t1::Speedometer;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dashboard = Dashboard::find("d1").on(&tx).await.unwrap();
    // `minivan.dashboard = dashboard`: the minivan holds a new speedometer.
    let minivan =
        Graph::create(Minivan::new()).through_parent(Minivan::dashboard, Graph::of(&dashboard));
    let speedometers = minivan.targets(Minivan::speedometer);
    if speedometers.len() != 1 || !speedometers[0].new_record() {
        panic!("the speedometer is made by the assignment");
    }
    // Both keys are text the table does not make, so the ones to save are given theirs.
    let minivan = Graph::create(Minivan::new().set(Minivan::minivan_id, "mnew"))
        .belongs_to(
            Minivan::speedometer,
            Speedometer::new().set(Speedometer::speedometer_id, "snew"),
        )
        .through_parent(Minivan::dashboard, Graph::of(&dashboard))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let through = minivan.related(Minivan::dashboard).first().on(&tx).await;
    check("L416", &through.unwrap());
    let speedometer = minivan.related(Minivan::speedometer).first().on(&tx).await;
    let speedometer = speedometer.unwrap().unwrap();
    let dashboard = speedometer.related(Speedometer::dashboard).first();
    check("L417", &dashboard.on(&tx).await.unwrap());
}

// ---- unit XI (D2811): the next read after the through key changes ------------------------------------------

/// `minivan.dashboard`, then `speedometer_id = s2`: the next read is the other dashboard (`:389`-`:395`).
#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_belongs_to_should_update_when_the_through_foreign_key_changes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut minivan = Minivan::find("m1").on(&tx).await.unwrap();
    minivan
        .related(Minivan::dashboard)
        .first()
        .on(&tx)
        .await
        .unwrap();
    unchecked(
        "L389",
        &["refute_predicate"],
        "a record holds no has_one target that can go stale: each read is a query",
    );
    let first = minivan.related(Minivan::dashboard).first().on(&tx).await;
    check("L390", &first.unwrap());
    minivan.speedometer_id = Some("s2".to_owned());
    unchecked(
        "L394",
        &["assert_predicate"],
        "a record holds no has_one target that can go stale: each read is a query",
    );
    let second = minivan.related(Minivan::dashboard).first().on(&tx).await;
    check("L395", &second.unwrap());
}

/// A minivan with no speedometer has no dashboard; once `speedometer_id` is set, the next read finds it (`:406`, `:407`).
#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_belongs_to_setting_belongs_to_foreign_key_after_nil_target_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let minivan = Minivan::new();
    let nil = minivan.clone().related(Minivan::dashboard).first();
    if nil.on(&tx).await.unwrap().is_some() {
        panic!("a new minivan has no dashboard");
    }
    let minivan = minivan.set(Minivan::speedometer_id, Some("s2".to_owned()));
    unchecked(
        "L406",
        &["assert_predicate"],
        "a record holds no has_one target that can go stale: each read is a query",
    );
    let second = minivan.related(Minivan::dashboard).first().on(&tx).await;
    check("L407", &second.unwrap());
}

/// `book.order_agreement`, then `book.order = Cpk::Order.new`: the through key changed. Rails asks whether the loaded target is stale (`:478`);
/// no target is held here, so the port asks whether the next read of the same book leaves it out.
#[tokio::test]
async fn associations__has_one_through_associations__test_cpk_stale_target() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    CrOrderAgreement::new()
        .set(CrOrderAgreement::order_id, Some(order.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut book = KqBookWithOrderAgreements::new()
        .set(KqBookWithOrderAgreements::author_id, 1)
        .set(KqBookWithOrderAgreements::id, 2)
        .set(KqBookWithOrderAgreements::order, &order)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = book
        .related(KqBookWithOrderAgreements::order_agreement)
        .first()
        .on(&tx)
        .await
        .unwrap();
    // `book.order = Cpk::Order.new`: the new order has no key yet, so the book's order key is nil.
    (book.shop_id, book.order_id) = (None, None);
    let after = book
        .related(KqBookWithOrderAgreements::order_agreement)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L478",
        &["assert_predicate"],
        before.is_some() && after.is_none(),
    );
}

/// `member_detail.member_type` after the detail is destroyed still reads (one statement) while the member exists, and is nil
/// once the member is destroyed too (`:327`, `:329`, `:335`). The detail value keeps the keys it was read with.
#[tokio::test]
async fn associations__has_one_through_associations__test_through_belongs_to_after_destroy() {
    use loco_orm_conformance::fixtures::members::GROUCHO;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Member::find(GROUCHO).on(&tx).await.unwrap();
    let detail = MemberDetail::new()
        .set(MemberDetail::member_id, member.id)
        .set(MemberDetail::extra_data, "Extra")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L327",
        &detail
            .related(MemberDetail::member_type)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    detail.clone().destroy().on(&tx).await.unwrap();
    let (reread, sql) = capture(detail.related(MemberDetail::member_type).first().on(&tx)).await;
    // `assert_not_nil` inside the block: a miss counts as a statement count that cannot match.
    check(
        "L329",
        &if reread.unwrap().is_some() {
            sql.statements.len()
        } else {
            usize::MAX
        },
    );
    member.clone().destroy().on(&tx).await.unwrap();
    let (reread, sql) = capture(detail.related(MemberDetail::member_type).first().on(&tx)).await;
    check(
        "L335",
        &if reread.unwrap().is_none() {
            sql.statements.len()
        } else {
            usize::MAX
        },
    );
}

/// `member.create_current_membership!`, then `member.build_club`: `member.club` is the club that was built (`:110`).
#[tokio::test]
async fn associations__has_one_through_associations__test_building_works_with_has_one_through_belongs_to(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Na::new()
        .set(Na::name, "Joe")
        .create()
        .on(&tx)
        .await
        .unwrap();
    member
        .assoc(Na::current_membership)
        .create(NaMembership::new())
        .on(&tx)
        .await
        .unwrap();
    // `new_member.build_club`: the membership is stored, so Rails stores the club with it (the recorded club has a key).
    let new_club = member.assoc(Na::club).create(NaClub::new()).on(&tx).await;
    let club = member.related(Na::club).first().on(&tx).await.unwrap();
    if club.as_ref() != Some(&new_club.unwrap()) {
        panic!("the member's club is the one built: {club:?}");
    }
    check("L110", &club);
}

/// The through reader is not cached when the join model has a default scope that reads state: the second account's carrier
/// is its own, whatever the current customer was before (`:444`, `:457`).
#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_do_not_cache_association_reader_if_the_though_method_has_default_scopes(
) {
    use loco_orm_conformance::ar::assoc::xi::{
        set_current_customer, XiCarrier, XiCustomer, XiCustomerCarrier, XiShopAccount,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let customer = XiCustomer::new().create().on(&tx).await.unwrap();
    let carrier = XiCarrier::new().create().on(&tx).await.unwrap();
    let join = XiCustomerCarrier::new()
        .set(XiCustomerCarrier::customer_id, *customer.id.get())
        .set(XiCustomerCarrier::carrier_id, carrier.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = XiShopAccount::new()
        .set(XiShopAccount::customer_carrier_id, join.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    set_current_customer(Some(*customer.id.get()));
    check(
        "L444",
        &account
            .related(XiShopAccount::carrier)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    set_current_customer(None);
    let other_carrier = XiCarrier::new().create().on(&tx).await.unwrap();
    let other_customer = XiCustomer::new().create().on(&tx).await.unwrap();
    let other_join = XiCustomerCarrier::new()
        .set(XiCustomerCarrier::customer_id, *other_customer.id.get())
        .set(XiCustomerCarrier::carrier_id, other_carrier.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let other_account = XiShopAccount::new()
        .set(XiShopAccount::customer_carrier_id, other_join.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L457",
        &other_account
            .related(XiShopAccount::carrier)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    set_current_customer(None);
}

/// `MemberDetail.new(member_type: member_type)`: the detail's `member` is a new record, the through record built with the
/// assignment (`:100`, `:102`).
#[tokio::test]
async fn associations__has_one_through_associations__test_building_multiple_associations_builds_through_record(
) {
    use loco_orm_conformance::ar::assoc::xi::{
        XiMember, XiMemberAdmittable, XiMemberDetail, XiMemberType,
    };
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member_type = XiMemberType::new().create().on(&tx).await.unwrap();
    let member = XiMember::new().create().on(&tx).await.unwrap();
    let one = Graph::create(XiMemberDetail::new())
        .through_parent(XiMemberDetail::member_type, Graph::of(&member_type));
    let through = one.targets(XiMemberDetail::member);
    check_held(
        "L100",
        &["assert_predicate"],
        through.len() == 1 && through[0].key_text().is_none(),
    );
    // `admittable` goes `through: :member` as well: both targets are on one through record.
    let two = Graph::create(XiMemberDetail::new())
        .through_parent(XiMemberDetail::member_type, Graph::of(&member_type))
        .through_parent(XiMemberDetail::admittable, Graph::of(&member));
    let through = two.targets(XiMemberDetail::member);
    let one_new = through.len() == 1 && through[0].key_text().is_none();
    // Both targets are on that one record.
    let before = XiMember::query().count().on(&tx).await.unwrap();
    let detail = two.save().on(&tx).await.unwrap();
    let after = XiMember::query().count().on(&tx).await.unwrap();
    let built = XiMember::find(detail.member_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    let both = built.member_type_id == Some(member_type.id)
        && matches!(built.admittable, Some(XiMemberAdmittable::XiMember(id)) if id == member.id);
    check_held(
        "L102",
        &["assert_predicate"],
        one_new && both && after == before + 1,
    );
}

/// `Member.new.club`: a member without a key has no membership, so no club.
#[tokio::test]
async fn associations__has_one_through_associations__test_uninitialized_has_one_through_should_return_nil_for_unsaved_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = Na::new().related(Na::club).first().on(&tx).await.unwrap();
    check("L234", &club);
}
