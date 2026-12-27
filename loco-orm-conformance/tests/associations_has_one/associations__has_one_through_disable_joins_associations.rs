//! `associations/has_one_through_disable_joins_associations_test.rb` (unit DJ, D231).
//!
//! `capture_sql { @member.organization }` is the statements of the reader. A `has_one` reader is
//! `LIMIT 1` with no order when joined (Rails `take`) and `first` (`ORDER BY id LIMIT 1`) when read
//! without joins, which is what `.take(..)` and `.first(..)` send here.
use loco_orm_conformance::ar::dj::one::{Developer, Firm, Member, MemberDetail, Project};
use loco_orm_conformance::prelude::*;

/// `fixtures :members, :organizations, :projects, :developers, :companies, :clubs, :memberships`
/// (`has_one_through_disable_joins_associations_test.rb:15`).
const FIXTURES: &[&str] = &[
    "members",
    "organizations",
    "projects",
    "developers",
    "companies",
    "clubs",
    "memberships",
];

/// `setup`: `@member.organization = organizations(:discordians); @member.save!` writes the
/// `member_details` row (`has_one :member_detail`).
async fn setup(tx: &Transaction<'_>) -> Member {
    let member = Member::find(1).on(tx).await.unwrap();
    MemberDetail::new()
        .set(MemberDetail::member_id, Some(member.id))
        .set(MemberDetail::organization_id, Some(Id::new(467_475_935)))
        .create()
        .on(tx)
        .await
        .unwrap();
    member
}

#[tokio::test]
async fn associations__has_one_through_disable_joins_associations__test_counting_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = setup(&tx).await;
    let (no_joins, nj) = capture(
        member
            .related(Member::organization_without_joins)
            .first()
            .on(&tx),
    )
    .await;
    let (joined, j) = capture(member.related(Member::organization).take().on(&tx)).await;
    check("L30#0", &joined.unwrap());
    check("L30#0", &no_joins.unwrap());
    check("L31", &nj.statements.len());
    check("L32", &j.statements.len());
    check_match("L33", &j.statements[0], "INNER JOIN");
    check_match("L35#0", &nj.statements[0], "INNER JOIN");
    check_match("L35#1", &nj.statements[1], "INNER JOIN");
}

#[tokio::test]
async fn associations__has_one_through_disable_joins_associations__test_nil_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Member::find(3).on(&tx).await.unwrap();
    let (joined, sql) = capture(member.related(Member::organization).take().on(&tx)).await;
    check("L41#0", &sql.statements.len());
    check("L41#0/1:assert_equal", &sql.statements.len());
    check("L41#1", &joined.unwrap());
    let (no_joins, sql) = capture(
        member
            .related(Member::organization_without_joins)
            .first()
            .on(&tx),
    )
    .await;
    check("L42#0", &sql.statements.len());
    check("L42#0/1:assert_equal", &sql.statements.len());
    check("L42#1", &no_joins.unwrap());
}

#[tokio::test]
async fn associations__has_one_through_disable_joins_associations__test_preload_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let members = Member::query()
        .preload(Member::organization)
        .preload(Member::organization_without_joins)
        .order(Member::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Reading a preloaded relation is an accessor on the loaded row: no statement.
    let (_, sql) = capture(std::future::ready(members[0].organization())).await;
    check("L47", &sql.statements.len());
    check("L47/1:assert_equal", &sql.statements.len());
    let (_, sql) = capture(std::future::ready(members[0].organization_without_joins())).await;
    check("L48", &sql.statements.len());
    check("L48/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_one_through_disable_joins_associations__test_has_one_through_with_belongs_to_on_disable_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::new()
        .set(Firm::name, "Adequate Holdings")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let project = Project::new()
        .set(Project::name, "Project 1")
        .set(Project::firm_id, Some(firm.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    Developer::new()
        .set(Developer::name, "Gorbypuff")
        .set(Developer::firm_id, Some(firm.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (joined, j) = capture(project.related(Project::lead_developer).take().on(&tx)).await;
    let (no_joins, nj) = capture(
        project
            .related(Project::lead_developer_disable_joins)
            .first()
            .on(&tx),
    )
    .await;
    check("L59#0", &joined.unwrap());
    check("L59#0", &no_joins.unwrap());
    check("L60", &nj.statements.len());
    check("L61", &j.statements.len());
    check_match("L62", &j.statements[0], "INNER JOIN");
    check_match("L64#0", &nj.statements[0], "INNER JOIN");
    check_match("L64#1", &nj.statements[1], "INNER JOIN");
}

#[tokio::test]
async fn associations__has_one_through_disable_joins_associations__test_disable_joins_through_with_enum_type(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = setup(&tx).await;
    let (read, j) = capture(member.related(Member::club).take().on(&tx)).await;
    read.unwrap();
    let (read, nj) = capture(member.related(Member::club_without_joins).first().on(&tx)).await;
    read.unwrap();
    check("L72", &j.statements.len());
    check("L73", &nj.statements.len());
    check_match("L75", &j.statements[0], "INNER JOIN");
    check_match("L77#0", &nj.statements[0], "INNER JOIN");
    check_match("L77#1", &nj.statements[1], "INNER JOIN");
    check_match("L80", &nj.statements[0], r#""memberships"\."type""#);
}
