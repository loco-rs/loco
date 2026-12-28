//! `associations/nested_through_associations_test.rb`.
//!
//! A nested `through` is a relation declared over relations (D101); reading it is
//! `owner.related(Model::rel)`, one statement joined back along every link. `includes(:x)` is
//! `.includes(Model::x)` and its loaded accessor cannot send a statement, so Rails'
//! `assert_no_queries` is `capture(accessor)` with zero statements. `assert_includes_and_joins_equal` is the typed
//! `.joins(..)` half (L665/L666, one statement) plus its `includes` half, `.eager_load(..)` over a
//! LEFT JOIN (`includes` with `references` does not join over a nested `through`) (L668/L669, one statement, parents deduped). Rails' `assert_empty` on an unloaded relation records
//! the statement, not rows: `check_held`.
//!
//! A table a chain visits twice (`similar_posts`, `Job#agents`, `Member#nested_sponsors`) is read
//! under an alias (D190); the target keeps its own name, so a typed filter names the target and
//! not an intermediate table. Conditions on an intermediate table of a chain
//! (`misc_post_first_blue_tags_2`) are `association-scope`; the STI rows over `comments.type`
//! (D393) join link by link, so the filter on `comments.type` is typed; a through over a string key (`organizations.name`, with
//! `as: :writer`) is `relation-primary-key`.
use crate::common::relation;
use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::ah::*;
use loco_orm_conformance::ar::assoc::f1::{Author as F1Author, Comment, Post as F1Post, Tag};
use loco_orm_conformance::ar::assoc::n1::*;
use loco_orm_conformance::ar::assoc::xd::{XdAuthorI, XdPostI, XdPostTaggingI, XdTagI};
use loco_orm_conformance::ar::pk::{PkAuthor, PkMember};
use loco_orm_conformance::fixtures::{
    categories, jobs, member_details, organizations, people, posts, references, sponsors,
};
use loco_orm_conformance::oracle::{
    check_held, check_relation_sql, check_sql_tail, known_gap, Dialect as OracleDialect,
};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :books, :posts, :subscriptions, :subscribers, :tags,
/// :taggings, :people, :readers, :references, :jobs, :ratings, :comments, :members,
/// :member_details, :member_types, :sponsors, :clubs, :organizations, :categories,
/// :categories_posts, :categorizations, :memberships, :essays`
/// (`nested_through_associations_test.rb:36`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "books",
    "posts",
    "subscriptions",
    "subscribers",
    "tags",
    "taggings",
    "people",
    "readers",
    "references",
    "jobs",
    "ratings",
    "comments",
    "members",
    "member_details",
    "member_types",
    "sponsors",
    "clubs",
    "organizations",
    "categories",
    "categories_posts",
    "categorizations",
    "memberships",
    "essays",
];

const DAVID: i64 = 1;
/// `posts(:sti_comments)`.
const STI_COMMENTS: i64 = 4;
const BOB: i64 = 3;
const GROUCHO: i64 = 1;
const GENERAL_TAG: i64 = 1;
const FOUNDING: i64 = 1;

/// The `joins` half of `assert_includes_and_joins_equal`: one statement, `query.order(:id)`,
/// `.to_a.uniq`. Records `L665` (the statement count) and `L666` (the rows).
macro_rules! includes_equal {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all().on($tx)).await;
        check("L668", &sql.statements.len());
        let mut rows: Vec<_> = rows.unwrap().iter().map(|r| (**r).clone()).collect();
        rows.dedup_by_key(|r| r.id);
        check("L669", &rows);
    }};
}

macro_rules! joins_equal {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all().on($tx)).await;
        check("L665", &sql.statements.len());
        let mut rows = rows.unwrap();
        rows.dedup_by_key(|r| r.id);
        check("L666", &rows);
    }};
}

/// `joins_equal!` for a chain that reads a table twice: its statement is compared with Rails'
/// (`join-alias-name`).
macro_rules! joins_equal_alias {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all().on($tx)).await;
        check("L665", &sql.statements.len());
        // The join statement itself; the fixture accessors before it are setup.
        check_sql_tail("L665", &sql);
        let mut rows = rows.unwrap();
        rows.dedup_by_key(|r| r.id);
        check("L666", &rows);
    }};
}

/// Unrecorded in the oracle (Rails records the statement, not rows): fail the port directly.
#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites of the port pass the values by value; test code"
)]
fn same<T: PartialEq + std::fmt::Debug>(a: T, b: T) {
    if a != b {
        panic!("{a:?} != {b:?}");
    }
}

fn is_true(v: bool) {
    if !v {
        panic!("expected true");
    }
}

/// A loaded association as the relation the oracle records.
#[allow(
    clippy::unnecessary_wraps,
    reason = "the signature mirrors the shape the port's call sites expect; test code"
)]
fn loaded<T: Clone>(rows: &[T]) -> loco_orm::Result<Vec<T>> {
    Ok(rows.to_vec())
}

/// `assert_no_queries { .. }` on a loaded accessor.
macro_rules! no_queries {
    ($key:literal, $e:expr) => {{
        let (v, sql) = capture(async { $e }).await;
        check($key, &sql.statements.len());
        v
    }};
}

/// `Author` with `has_many :tagging_tags, through: :taggings, source: :tag`, over the `Tagging` whose scoped `tag`
/// names `Tag.tagging` as its inverse (`with_automatic_scope_inversing`).
#[model(table_name = "authors")]
#[has_many(posts: XdPostI, foreign_key = author_id)]
#[has_many(taggings: XdPostTaggingI, through = posts, source = taggings)]
#[has_many(tagging_tags: XdTagI, through = taggings, source = tag)]
pub struct InvAuthor {
    pub id: Id<InvAuthor>,
    pub name: String,
}

/// `Author` with `ordered_posts` (`-> { distinct }, through: :ordered_tags, source: :tagged_posts`).
#[model(table_name = "authors")]
#[has_many(posts: OrdPost, foreign_key = author_id)]
#[has_many(ordered_tags: OrderedTag, through = posts, source = ordered_tags)]
#[has_many(ordered_posts: OrdTarget, through = ordered_tags, source = tagged_posts, scope = loco_orm::Query::distinct)]
pub struct OrdAuthor {
    pub id: Id<OrdAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}

#[model(table_name = "posts")]
#[has_many(taggings: OrdPostTagging, as = taggable)]
#[has_many(ordered_tags: OrderedTag, through = taggings, source = ordered_tag)]
pub struct OrdPost {
    pub id: Id<OrdPost>,
    pub author_id: Option<Id<OrdAuthor>>,
}

#[model(table_name = "taggings")]
#[belongs_to(ordered_tag: OrderedTag, foreign_key = tag_id)]
pub struct OrdPostTagging {
    pub id: Id<OrdPostTagging>,
    pub tag_id: Option<Id<OrderedTag>>,
    #[polymorphic(OrdPost = "Post")]
    pub taggable: OrdPostTaggable,
}

/// `OrderedTag < Tag`: `has_many :ordered_taggings, -> { order("taggings.id DESC") }`.
#[model(table_name = "tags")]
#[has_many(ordered_taggings: OrdTagging, foreign_key = tag_id, scope = |q| q.order(OrdTagging::id.desc()))]
#[has_many(tagged_posts: OrdTarget, through = ordered_taggings, source = taggable, source_type = OrdTarget)]
pub struct OrderedTag {
    pub id: Id<OrderedTag>,
}

#[model(table_name = "taggings")]
pub struct OrdTagging {
    pub id: Id<OrdTagging>,
    pub tag_id: Option<Id<OrderedTag>>,
    #[polymorphic(OrdTarget = "Post")]
    pub taggable: OrdTaggingTaggable,
}

/// The row as Rails records it: an `Author`.
fn author_record(author: &OrdAuthor) -> serde_json::Value {
    let mut record = loco_orm_conformance::ser::record(author);
    record["__record"] = serde_json::json!("Author");
    record
}

/// The posts the chain ends in.
#[model(table_name = "posts")]
pub struct OrdTarget {
    pub id: Id<OrdTarget>,
}

// ---- has_many through -------------------------------------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L61",
        &relation(
            "Tag",
            &david
                .related(Author::tags)
                .order(Tag::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_queries_count(5) { Author.includes(:tags).first }`: the posts, the taggings, the
    // tags, and each tag's `tagging` (Tagging's `belongs_to :tag, -> { includes(:tagging) }`).
    let (author, sql) = capture(
        Author::query()
            .includes(Author::scoped_tags)
            .order(Author::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L65", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let mut tags = author.scoped_tags().to_vec();
    tags.sort_by_key(|t| t.id);
    let read = no_queries!("L68", relation("Tag", &loaded(&tags)));
    check("L68/0:assert_equal", &read);
    // `assert tag_reflection.scope`, `assert_not taggings_reflection.scope`.
    check_held(
        "L76",
        &["assert"],
        loco_orm::RelationInfo::describe(PostTagging::scoped_tag).scoped,
    );
    check_held(
        "L77",
        &["refute"],
        !loco_orm::RelationInfo::describe(Tag::taggings).scoped,
    );
    // The scope stays and the inverse is known, so each tag already holds the tagging it was read for: `assert_queries_count(4) { Author.includes(:tags).first }`.
    let (_, sql) = capture(
        XdAuthorI::query()
            .includes(XdAuthorI::tags)
            .order(XdAuthorI::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L80", &sql.statements.len());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Author::query()
            .joins(Author::tags)
            .filter(Tag::id.eq(Id::<Tag>::new(GENERAL_TAG)))
            .order(Author::id)
    );
    includes_equal!(
        &tx,
        Author::query()
            .eager_load(Author::tags)
            .filter(Tag::id.eq(Id::<Tag>::new(GENERAL_TAG)))
            .order(Author::id)
    );
    // `where("taggings.taggable_type" => "FakeModel")`: the polymorphism of taggings is observed.
    let fake = Author::query()
        .joins(Author::tags)
        .filter(condition("taggings.taggable_type = 'FakeModel'"))
        .all()
        .on(&tx)
        .await;
    check_held("L92", &["assert_empty"], fake.unwrap().is_empty());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_has_many_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let subscribers = david
        .related(Author::subscribers)
        .order(Subscriber::nick)
        .all()
        .on(&tx)
        .await;
    check("L100", &relation("Subscriber", &subscribers));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_has_many_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (author, sql) = capture(
        Author::query()
            .includes(Author::subscribers)
            .order(Author::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L105", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let mut subscribers = author.subscribers().to_vec();
    subscribers.sort_by_key(|s| s.nick.clone());
    let read = no_queries!("L106", subscribers.clone());
    check("L106/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_has_many_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Author::query()
            .joins(Author::subscribers)
            .filter(Subscriber::nick.eq("alterself"))
            .order(Author::id)
    );
    includes_equal!(
        &tx,
        Author::query()
            .eager_load(Author::subscribers)
            .filter(Subscriber::nick.eq("alterself"))
            .order(Author::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_one_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO).on(&tx).await.unwrap();
    check(
        "L123",
        &relation(
            "MemberType",
            &groucho
                .related(Member::nested_member_types)
                .order(MemberType::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_one_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (member, sql) = capture(
        Member::query()
            .includes(Member::nested_member_types)
            .order(Member::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L127", &sql.statements.len());
    let member = member.unwrap().unwrap();
    let read = no_queries!(
        "L129",
        relation("MemberType", &loaded(member.nested_member_types()))
    );
    check("L129/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_one_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal_alias!(
        &tx,
        Member::query()
            .joins(Member::nested_member_types)
            .filter(MemberType::id.eq(Id::<MemberType>::new(FOUNDING)))
            .order(Member::id)
    );
    includes_equal!(
        &tx,
        Member::query()
            .eager_load(Member::nested_member_types)
            .filter(MemberType::id.eq(Id::<MemberType>::new(FOUNDING)))
            .order(Member::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_one_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO).on(&tx).await.unwrap();
    check(
        "L145",
        &relation(
            "Sponsor",
            &groucho
                .related(Member::nested_sponsors)
                .order(Sponsor::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_one_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (member, sql) = capture(
        Member::query()
            .includes(Member::nested_sponsors)
            .order(Member::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L149", &sql.statements.len());
    let member = member.unwrap().unwrap();
    let read = no_queries!(
        "L151",
        relation("Sponsor", &loaded(member.nested_sponsors()))
    );
    check("L151/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_one_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal_alias!(
        &tx,
        Member::query()
            .joins(Member::nested_sponsors)
            .filter(Sponsor::id.eq(Id::<Sponsor>::new(
                sponsors::MOUSTACHE_CLUB_SPONSOR_FOR_GROUCHO
            )))
            .order(Member::id)
    );
    includes_equal!(
        &tx,
        Member::query()
            .eager_load(Member::nested_sponsors)
            .filter(Sponsor::id.eq(Id::<Sponsor>::new(
                sponsors::MOUSTACHE_CLUB_SPONSOR_FOR_GROUCHO
            )))
            .order(Member::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_many_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO).on(&tx).await.unwrap();
    check(
        "L169",
        &relation(
            "MemberDetail",
            &groucho
                .related(Member::organization_member_details)
                .order(MemberDetail::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_many_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (member, sql) = capture(
        Member::query()
            .includes(Member::organization_member_details)
            .order(Member::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L175", &sql.statements.len());
    let member = member.unwrap().unwrap();
    let mut details = member.organization_member_details().to_vec();
    details.sort_by_key(|d| d.id);
    let read = no_queries!("L178", details);
    check("L178/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_many_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Member::query()
            .joins(Member::organization_member_details)
            .filter(MemberDetail::id.eq(Id::<MemberDetail>::new(member_details::GROUCHO)))
            .order(MemberDetail::id)
            .order(Member::id)
    );
    includes_equal!(
        &tx,
        Member::query()
            .eager_load(Member::organization_member_details)
            .filter(MemberDetail::id.eq(Id::<MemberDetail>::new(member_details::GROUCHO)))
            .order(MemberDetail::id)
            .order(Member::id)
    );
    let none = Member::query()
        .joins(Member::organization_member_details)
        .filter(MemberDetail::id.eq(Id::<MemberDetail>::new(9)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held("L190", &["assert_empty"], none.is_empty());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_many_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO).on(&tx).await.unwrap();
    check(
        "L199",
        &relation(
            "MemberDetail",
            &groucho
                .related(Member::organization_member_details_2)
                .order(MemberDetail::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_many_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (member, sql) = capture(
        Member::query()
            .includes(Member::organization_member_details_2)
            .order(Member::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L204", &sql.statements.len());
    let member = member.unwrap().unwrap();
    let mut details = member.organization_member_details_2().to_vec();
    details.sort_by_key(|d| d.id);
    let read = no_queries!("L209", details);
    check("L209/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_many_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Member::query()
            .joins(Member::organization_member_details_2)
            .filter(MemberDetail::id.eq(Id::<MemberDetail>::new(member_details::GROUCHO)))
            .order(MemberDetail::id)
            .order(Member::id)
    );
    includes_equal!(
        &tx,
        Member::query()
            .eager_load(Member::organization_member_details_2)
            .filter(MemberDetail::id.eq(Id::<MemberDetail>::new(member_details::GROUCHO)))
            .order(MemberDetail::id)
            .order(Member::id)
    );
    let none = Member::query()
        .joins(Member::organization_member_details_2)
        .filter(MemberDetail::id.eq(Id::<MemberDetail>::new(9)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held("L221", &["assert_empty"], none.is_empty());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L313",
        &relation(
            "Tag",
            &david
                .related(Author::tagging_tags)
                .order(Tag::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_queries_count(5) { Author.includes(:tagging_tags).first }`: the posts, the
    // taggings, the tags, and each tag's `tagging` (the `tag` association's scope).
    let (author, sql) = capture(
        Author::query()
            .includes(Author::scoped_tagging_tags)
            .order(Author::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L317", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let mut tags = author.scoped_tagging_tags().to_vec();
    tags.sort_by_key(|t| t.id);
    let read = no_queries!("L320", relation("Tag", &loaded(&tags)));
    check("L320/0:assert_equal", &read);
    // `assert tag_reflection.scope`, `assert_not taggings_reflection.scope`.
    check_held(
        "L328",
        &["assert"],
        loco_orm::RelationInfo::describe(PostTagging::scoped_tag).scoped,
    );
    check_held(
        "L329",
        &["refute"],
        !loco_orm::RelationInfo::describe(Tag::taggings).scoped,
    );
    // The scope stays and the inverse is known, so each tag already holds the tagging it was read for: `assert_queries_count(4) { Author.includes(:tagging_tags).first }`.
    let (_, sql) = capture(
        InvAuthor::query()
            .includes(InvAuthor::tagging_tags)
            .order(InvAuthor::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L332", &sql.statements.len());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Author::query()
            .joins(Author::tagging_tags)
            .filter(Tag::id.eq(Id::<Tag>::new(GENERAL_TAG)))
            .order(Author::id)
    );
    includes_equal!(
        &tx,
        Author::query()
            .eager_load(Author::tagging_tags)
            .filter(Tag::id.eq(Id::<Tag>::new(GENERAL_TAG)))
            .order(Author::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_belongs_to_with_has_many_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let categorization = Categorization::find(1).on(&tx).await.unwrap();
    let taggings = categorization
        .related(Categorization::post_taggings)
        .order(PostTagging::id)
        .all()
        .on(&tx)
        .await;
    check("L349", &relation("Tagging", &taggings));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_belongs_to_with_has_many_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (categorization, sql) = capture(
        Categorization::query()
            .includes(Categorization::post_taggings)
            .order(Categorization::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L354", &sql.statements.len());
    let categorization = categorization.unwrap().unwrap();
    let mut taggings = categorization.post_taggings().to_vec();
    taggings.sort_by_key(|t| t.id);
    let read = no_queries!("L357", taggings);
    check("L357/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_belongs_to_with_has_many_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Categorization::query()
            .joins(Categorization::post_taggings)
            .filter(PostTagging::id.eq(Id::<PostTagging>::new(1)))
            .order(PostTagging::id)
            .order(Categorization::id)
    );
    includes_equal!(
        &tx,
        Categorization::query()
            .eager_load(Categorization::post_taggings)
            .filter(PostTagging::id.eq(Id::<PostTagging>::new(1)))
            .order(PostTagging::id)
            .order(Categorization::id)
    );
}

// ---- has_one through --------------------------------------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_with_has_one_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO).on(&tx).await.unwrap();
    check(
        "L373",
        &groucho
            .related(Member::nested_member_type)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_with_has_one_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (member, sql) = capture(
        Member::query()
            .includes(Member::nested_member_type)
            .order(Member::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L377", &sql.statements.len());
    let member = member.unwrap().unwrap();
    let read = no_queries!("L380", member.nested_member_type().cloned());
    check("L380/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_with_has_one_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal_alias!(
        &tx,
        Member::query()
            .joins(Member::nested_member_type)
            .filter(MemberType::id.eq(Id::<MemberType>::new(FOUNDING)))
            .order(Member::id)
    );
    includes_equal!(
        &tx,
        Member::query()
            .eager_load(Member::nested_member_type)
            .filter(MemberType::id.eq(Id::<MemberType>::new(FOUNDING)))
            .order(Member::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_through_with_belongs_to_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = PkMember::find(GROUCHO).on(&tx).await.unwrap();
    check(
        "L396",
        &groucho
            .related(PkMember::club_category)
            .first()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_through_with_belongs_to_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (member, sql) = capture(
        PkMember::query()
            .includes(PkMember::club_category)
            .order(PkMember::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L411", &sql.statements.len());
    let member = member.unwrap().unwrap();
    let read = no_queries!("L414", member.club_category());
    check("L414/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_through_with_belongs_to_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        PkMember::query()
            .joins(PkMember::club_category)
            .filter(Category::id.eq(Id::<Category>::new(categories::TECHNOLOGY)))
            .order(PkMember::id)
    );
    includes_equal!(
        &tx,
        PkMember::query()
            .eager_load(PkMember::club_category)
            .filter(Category::id.eq(Id::<Category>::new(categories::TECHNOLOGY)))
            .order(PkMember::id)
    );
}

// ---- distinct, repeated tables, foreign keys --------------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_distinct_has_many_through_a_has_many_through_association_on_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L428",
        &relation(
            "Tag",
            &david
                .related(Author::distinct_tags)
                .order(Tag::name)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_distinct_has_many_through_a_has_many_through_association_on_through_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let subscribers = david
        .related(Author::distinct_subscribers)
        .order(Subscriber::nick)
        .all()
        .on(&tx)
        .await;
    check("L433", &relation("Subscriber", &subscribers));
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_a_table_referenced_multiple_times(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = PkAuthor::find(BOB).on(&tx).await.unwrap();
    // `author.similar_posts.sort_by(&:id)`.
    let similar = bob
        .related(PkAuthor::similar_posts)
        .order(F1Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L439", &similar);
    // `Author.joins(:similar_posts).where("posts.id" => ..)`: the posts the chain ends in.
    let authors = PkAuthor::query()
        .joins(PkAuthor::similar_posts)
        .filter(F1Post::id.eq(Id::<F1Post>::new(posts::MISC_BY_BOB)))
        .distinct()
        .order(PkAuthor::id);
    let authors = authors.all().on(&tx).await;
    let authors = authors.unwrap();
    check("L444", &authors);
    // The polymorphism of taggings is observed in both joins of the table (Rails' name for the other
    // one is `taggings_authors_join`).
    for (key, table) in [("L448", "taggings"), ("L450", "taggings_1")] {
        let fake = PkAuthor::query()
            .joins(PkAuthor::similar_posts)
            .filter(condition(&format!("{table}.taggable_type = 'FakeModel'")))
            .all()
            .on(&tx)
            .await;
        check_held(key, &["assert_empty"], fake.unwrap().is_empty());
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_scope_on_polymorphic_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = OrdAuthor::query()
        .joins(OrdAuthor::ordered_posts)
        .filter(OrdTarget::id.eq(Id::<OrdTarget>::new(posts::MISC_BY_BOB)))
        .distinct()
        .order(OrdAuthor::id);
    let authors = authors.all().on(&tx).await;
    let authors = authors.unwrap();
    check(
        "L455",
        &authors.iter().map(author_record).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_foreign_key_option_on_through_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Person::find(people::DAVID).on(&tx).await.unwrap();
    check(
        "L459",
        &relation(
            "Post",
            &david
                .related(Person::agents_posts)
                .order(F1Post::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
    let unicyclist = Reference::find(references::DAVID_UNICYCLIST)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L460",
        &relation(
            "Author",
            &unicyclist
                .related(Reference::agents_posts_authors)
                .order(F1Author::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
    let references = Reference::query()
        .joins(Reference::agents_posts_authors)
        .filter(F1Author::id.eq(Id::<F1Author>::new(DAVID)))
        .order(Reference::id);
    let references = references.all().on(&tx).await;
    check("L463", &relation("Reference", &references));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_foreign_key_option_on_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let unicyclist = Job::find(jobs::UNICYCLIST).on(&tx).await.unwrap();
    check(
        "L467",
        &relation(
            "Person",
            &unicyclist
                .related(Job::agents)
                .order(Person::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `Job.joins(:agents)`: one row per agent, the job twice.
    let joined = Job::query().joins(Job::agents).order(Job::id);
    let joined = joined.all().on(&tx).await;
    check("L470", &relation("Job", &joined));
}

// ---- conditions on through and source associations --------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_through_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = Author::find(BOB).on(&tx).await.unwrap();
    check(
        "L536",
        &relation(
            "Tag",
            &bob.related(Author::misc_post_first_blue_tags)
                .order(Tag::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_source_associations(
) {
    // `where(posts: { title: .. })` on the middle `posts` link of `through: :posts`: a condition
    // on a table other than the target of the relation.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = Author::find(BOB).on(&tx).await.unwrap();
    check(
        "L559",
        &relation(
            "Tag",
            &bob.related(Author::misc_post_first_blue_tags_2)
                .order(Tag::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_foreign_key_option_on_the_source_reflection_through_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let nsa = Organization::find(organizations::NSA)
        .on(&tx)
        .await
        .unwrap();
    let general = Id::<Category>::new(categories::GENERAL);
    let categories = nsa
        .related(Organization::author_essay_categories)
        .order(Category::id)
        .all()
        .on(&tx)
        .await;
    check("L589", &relation("Category", &categories));
    let orgs = Organization::query()
        .joins(Organization::author_essay_categories)
        .filter(Category::id.eq(general))
        .order(Organization::id)
        .all()
        .on(&tx)
        .await;
    check("L593", &relation("Organization", &orgs));
    let owned = nsa
        .related(Organization::author_owned_essay_category)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L595", &owned);
    let orgs = Organization::query()
        .joins(Organization::author_owned_essay_category)
        .filter(Category::id.eq(general))
        .order(Organization::id)
        .all()
        .on(&tx)
        .await;
    check("L599", &relation("Organization", &orgs));
}

// ---- polymorphic source -----------------------------------------------------------------------

/// `CakeDesigner.create!(chef: Chef.new)` ... `Hotel.create!(departments: [department])`.
async fn hotel(tx: &Transaction<'_>) -> (CakeDesigner, DrinkDesigner, Hotel) {
    let cake = CakeDesigner::new().create().on(tx).await.unwrap();
    let drink = DrinkDesigner::new().create().on(tx).await.unwrap();
    let hotel = Hotel::new().create().on(tx).await.unwrap();
    let department = Department::new()
        .set(Department::hotel_id, hotel.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    Chef::new()
        .set(Chef::employable, Employable::from(cake.id))
        .set(Chef::department_id, department.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    Chef::new()
        .set(Chef::employable, Employable::from(drink.id))
        .set(Chef::department_id, department.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    (cake, drink, hotel)
}

#[tokio::test]
async fn associations__nested_through_associations__test_polymorphic_has_many_through_when_through_association_has_not_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    hotel(&tx).await;
    let hotel = Hotel::query()
        .includes(Hotel::cake_designers)
        .includes(Hotel::drink_designers)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L618",
        &relation("CakeDesigner", &loaded(hotel.cake_designers())),
    );
    check(
        "L619",
        &relation("DrinkDesigner", &loaded(hotel.drink_designers())),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_polymorphic_has_many_through_when_through_association_has_already_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    hotel(&tx).await;
    let hotel = Hotel::query()
        .includes(Hotel::chefs)
        .includes(Hotel::cake_designers)
        .includes(Hotel::drink_designers)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L629",
        &relation("CakeDesigner", &loaded(hotel.cake_designers())),
    );
    check(
        "L630",
        &relation("DrinkDesigner", &loaded(hotel.drink_designers())),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_polymorphic_has_many_through_joined_different_table_twice(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    hotel(&tx).await;
    // `Hotel.joins(:cake_designers, :drink_designers).take`: both chains read `departments`
    // and `chefs`, the second under aliases.
    let found = Hotel::query()
        .joins(Hotel::cake_designers)
        .joins(Hotel::drink_designers)
        .take()
        .on(&tx)
        .await
        .unwrap();
    check("L639", &found);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_polymorphic_with_scope() {
    // `authors_of_essays_named_bob`: through `essays` whose `writer_id` names `authors.name`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    SrNPost::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let post = SrNPost::new()
        .set(SrNPost::title, "Catchy Title")
        .set(SrNPost::body, "Interesting body.")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let category = SrNCategory::new()
        .set(SrNCategory::name, "Anything")
        .create()
        .on(&tx)
        .await
        .unwrap();
    SrNCategoryPost::new()
        .set(SrNCategoryPost::category_id, category.id)
        .set(SrNCategoryPost::post_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    SrNEssay::new()
        .set(SrNEssay::writer_id, "Bob")
        .set(SrNEssay::writer_type, "Author")
        .set(SrNEssay::category_id, "Anything")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (n, sql) = Box::pin(capture(async {
        SrNPost::query()
            .joins(SrNPost::authors_of_essays_named_bob)
            .count()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check_sql_tail("L652", &sql);
    check("L652", &n);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_reset_source_reflection_after_loading_is_complete(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let preloaded = Category::query()
        .preload(Category::ordered_post_comments)
        .find_many([1, 2])
        .on(&tx)
        .await
        .unwrap();
    let original = Category::find(2).on(&tx).await.unwrap();
    let ids = original
        .related(Category::ordered_post_comments)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    let last = preloaded.last().unwrap();
    let from_preload = last
        .ordered_post_comments()
        .iter()
        .map(|c| c.id.into_inner())
        .collect::<Vec<_>>();
    check("L658#0", &from_preload);
    check("L658#0", &ids);
}

/// `Post.joins(:special_comments_ratings).where(id: ..)`: a through relation's join brings only its
/// target into the scope, so the typed `comments.type` condition, whose SQL is compared, joins link
/// by link; the join of the through relation takes the condition as text.
#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_sti_on_through_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = AhPost::find(Id::new(STI_COMMENTS)).on(&tx).await.unwrap();
    let ratings = post
        .related(AhPost::special_comments_ratings)
        .order(AhRating::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L475", &ratings);
    // Ensure STI is respected in the join: each `assert_empty` / `assert_not_empty` records the
    // relation's SQL.
    for (key, kind) in [
        ("L479", StiAhCommentKind::Comment),
        ("L480", StiAhCommentKind::SpecialComment),
        ("L481", StiAhCommentKind::SubSpecialComment),
    ] {
        let scope = AhPost::query()
            .joins(AhPost::special_comments)
            .joins(AhSpecialComment::ratings)
            .filter(AhPost::id.eq(Id::<AhPost>::new(STI_COMMENTS)))
            .filter(AhSpecialComment::type_.eq(kind));
        let (rows, sql) = capture(scope.all().on(&tx)).await;
        check_relation_sql(key, &sql);
        // `assert_empty` for `Comment`, `assert_not_empty` for the two STI kinds.
        // The through relation itself in the join; its links are not in the typed scope.
        let through = AhPost::query()
            .joins(AhPost::special_comments_ratings)
            .filter(AhPost::id.eq(Id::<AhPost>::new(STI_COMMENTS)))
            .filter(loco_orm::raw::condition("comments.type = ?").bind(kind))
            .all()
            .on(&tx)
            .await;
        if through.unwrap().is_empty() != (kind == StiAhCommentKind::Comment) {
            panic!("{key}: the through join returned the wrong rows");
        }
        if rows.unwrap().is_empty() != (kind == StiAhCommentKind::Comment) {
            panic!("{key}: the STI join returned the wrong rows");
        }
    }
}

/// As above, over a nested through (`special_comments_ratings_taggings`).
#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_sti_on_nested_through_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = AhPost::find(Id::new(STI_COMMENTS)).on(&tx).await.unwrap();
    let taggings = post
        .related(AhPost::special_comments_ratings_taggings)
        .order(AhTagging::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L486", &relation("Tagging", &loaded(&taggings)));
    for (key, kind) in [
        ("L489", StiAhCommentKind::Comment),
        ("L490", StiAhCommentKind::SpecialComment),
    ] {
        let scope = AhPost::query()
            .joins(AhPost::special_comments)
            .joins(AhSpecialComment::ratings)
            .joins(AhRating::taggings)
            .filter(AhPost::id.eq(Id::<AhPost>::new(STI_COMMENTS)))
            .filter(AhSpecialComment::type_.eq(kind));
        let (rows, sql) = capture(scope.all().on(&tx)).await;
        check_relation_sql(key, &sql);
        // The through relation itself in the join; its links are not in the typed scope.
        let through = AhPost::query()
            .joins(AhPost::special_comments_ratings_taggings)
            .filter(AhPost::id.eq(Id::<AhPost>::new(STI_COMMENTS)))
            .filter(loco_orm::raw::condition("comments.type = ?").bind(kind))
            .all()
            .on(&tx)
            .await;
        if through.unwrap().is_empty() != (kind == StiAhCommentKind::Comment) {
            panic!("{key}: the through join returned the wrong rows");
        }
        if rows.unwrap().is_empty() != (kind == StiAhCommentKind::Comment) {
            panic!("{key}: the STI join returned the wrong rows");
        }
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_source_associations_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.includes(:misc_post_first_blue_tags_2).third`: the scope on `posts` sits on an
    // intermediate link of the through relation.
    let (author, sql) = capture(
        Author::query()
            .includes(Author::misc_post_first_blue_tags_2)
            .order(Author::id)
            .nth(2)
            .on(&tx),
    )
    .await;
    check("L563", &sql.statements.len());
    check("L563/1:assert_equal", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let tags = no_queries!("L566", author.misc_post_first_blue_tags_2().to_vec());
    // `assert_equal [blue], ..` sits inside `assert_no_queries`: the oracle records only the count.
    same(
        tags.iter().map(|t| *t.id.get()).collect::<Vec<_>>(),
        vec![3],
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_through_association_preload_doesnt_reset_source_association_if_already_preloaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .includes(Author::posts.includes(Post::first_blue_tags_2))
        .includes(Author::misc_post_first_blue_tags_2)
        .order(Author::id)
        .nth(2)
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let tags = no_queries!(
        "L575",
        author.posts().first().unwrap().first_blue_tags_2().to_vec()
    );
    same(
        tags.iter().map(|t| *t.id.get()).collect::<Vec<_>>(),
        vec![3],
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_source_associations_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails adds a pointless `tags.id = tags.id` to force `includes` to join; it only matters to
    // the `includes` half, where it drops the authors the LEFT JOIN left without a tag.
    joins_equal!(
        &tx,
        Author::query()
            .joins(Author::misc_post_first_blue_tags_2)
            .order(Author::id)
    );
    includes_equal!(
        &tx,
        Author::query()
            .eager_load(Author::misc_post_first_blue_tags_2)
            // Rails' `where("tags.id = tags.id")`: true only for a joined tag, so it drops authors
            // the LEFT JOIN left without one (`IS NOT NULL` is the same predicate).
            .filter(Tag::id.is_not_null())
            .order(Author::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_through_associations_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_empty Author.where("tags.id" => 100).joins(:misc_post_first_blue_tags)`.
    let none = Author::query()
        .joins(Author::misc_post_first_blue_tags)
        .filter(Tag::id.eq(Id::<Tag>::new(100)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held("L540", &["assert_empty"], none.is_empty());
    let (author, sql) = capture(
        Author::query()
            .includes(Author::misc_post_first_blue_tags)
            .order(Author::id)
            .nth(2)
            .on(&tx),
    )
    .await;
    check("L542", &sql.statements.len());
    check("L542/1:assert_equal", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let tags = author.misc_post_first_blue_tags().to_vec();
    let read = no_queries!("L545", relation("Tag", &loaded(&tags)));
    check("L545/0:assert_equal", &read);
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_through_associations_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails adds a pointless `tags.id = tags.id` to force `includes` to join; it only matters to
    // the `includes` half, where it drops the authors the LEFT JOIN left without a tag.
    joins_equal!(
        &tx,
        Author::query()
            .joins(Author::misc_post_first_blue_tags)
            .order(Author::id)
    );
    includes_equal!(
        &tx,
        Author::query()
            .eager_load(Author::misc_post_first_blue_tags)
            // Rails' `where("tags.id = tags.id")`: true only for a joined tag, so it drops authors
            // the LEFT JOIN left without one (`IS NOT NULL` is the same predicate).
            .filter(Tag::id.is_not_null())
            .order(Author::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_should_not_be_autosaved(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `c = Categorization.new; c.author = authors(:david)`: a new row whose author is David.
    let shape = Categorization::new().set(Categorization::author_id, Id::new(1));
    let read = |c: &Categorization| {
        c.related(Categorization::post_taggings)
            .order(PostTagging::id)
            .all()
            .on(&tx)
    };
    let before = shape
        .clone()
        .related(Categorization::post_taggings)
        .order(PostTagging::id)
        .all()
        .on(&tx)
        .await;
    check("L606", &relation("Tagging", &before));
    // `c.save`: one statement, the categorization's; the taggings it read are rows of their own, and stay as they were.
    let (saved, sql) = capture(shape.create().on(&tx)).await;
    let saved = saved.unwrap();
    if sql.statements.len() != 1 {
        panic!("the save sent {:?}", sql.statements);
    }
    check("L608", &relation("Tagging", &read(&saved).await));
}
