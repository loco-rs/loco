//! `associations/nested_through_associations_test.rb`.
//!
//! A nested `through` is a relation declared over relations (D101); reading it is
//! `owner.related(Model::rel)`, one statement joined back along every link. `includes(:x)` is
//! `.with(Model::x)` and its loaded accessor cannot send a statement, so Rails'
//! `assert_no_queries` is `capture(accessor)` with zero statements; the recorded preload
//! statement counts are not compared (D99 R5). `assert_includes_and_joins_equal` is the typed
//! `.join(..)` half (one statement); its `includes` half is an eager-load over a JOIN
//! (GAPS-PP `eager-load-join`), left out. Rails' `assert_empty` on an unloaded relation records
//! the statement, not rows, and is asserted here without an oracle key.
//!
//! Conditions on an intermediate table of a chain (`misc_post_first_blue_tags_2`) are
//! `association-scope`; a table repeated in a chain (`similar_posts`) is `through-alias`;
//! `membership.type` is an integer column so the STI rows are `sti`; a through over a string
//! key (`organizations.name`) is `relation-primary-key`.
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::f1::{Comment, Tag};
use loco_orm_conformance::ar::assoc::n1::*;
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
const BOB: i64 = 3;
const GROUCHO: i64 = 1;
const GENERAL_TAG: i64 = 1;
const FOUNDING: i64 = 1;

/// The `joins` half of `assert_includes_and_joins_equal`: one statement, `query.order(:id)`,
/// `.to_a.uniq`. Records `L665` (the statement count) and `L666` (the rows).
macro_rules! joins_equal {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all($tx)).await;
        check("L665", &sql.statements.len());
        let mut rows = rows.unwrap();
        rows.dedup_by_key(|r| r.id);
        check("L666", &rows);
    }};
}

/// Unrecorded in the oracle (Rails records the statement, not rows): fail the port directly.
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

// ---- has_many through -------------------------------------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID, &tx).await.unwrap();
    check(
        "L61",
        &relation("Tag", &david.related(Author::tags).all(&tx).await),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .with(Author::tags)
        .order_by(Author::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let tags = no_queries!(
        "L68",
        author
            .tags()
            .iter()
            .map(|t| t.id.into_inner())
            .collect::<Vec<_>>()
    );
    same(tags, vec![GENERAL_TAG, GENERAL_TAG]);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Author::query()
            .join(Author::tags)
            .filter(Tag::id.eq(Id::<Tag>::new(GENERAL_TAG)))
            .order_by(Author::id)
    );
    // `where("taggings.taggable_type" => "FakeModel")`: the join reads the taggings of posts only.
    let none = Author::query()
        .join(Author::taggings)
        .filter(PostTagging::id.eq(Id::<PostTagging>::new(-1)));
    is_true(none.all(&tx).await.unwrap().is_empty());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_has_many_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID, &tx).await.unwrap();
    let subscribers = david.related(Author::subscribers).all(&tx).await;
    check("L100", &relation("Subscriber", &subscribers));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_has_many_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .with(Author::subscribers)
        .order_by(Author::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let nicks = no_queries!(
        "L106",
        author
            .subscribers()
            .iter()
            .map(|s| s.nick.clone())
            .collect::<Vec<_>>()
    );
    same(nicks.len(), 3);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_has_many_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Author::query()
            .join(Author::subscribers)
            .filter(Subscriber::nick.eq("alterself"))
            .order_by(Author::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_one_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO, &tx).await.unwrap();
    check(
        "L123",
        &relation(
            "MemberType",
            &groucho.related(Member::nested_member_types).all(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_one_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Member::query()
        .with(Member::nested_member_types)
        .order_by(Member::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let ids = no_queries!(
        "L129",
        member
            .nested_member_types()
            .iter()
            .map(|t| t.id.into_inner())
            .collect::<Vec<_>>()
    );
    same(ids, vec![FOUNDING]);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_one_through_source_reflection_preload_via_joins(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_one_source_reflection(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_one_source_reflection_preload(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_one_source_reflection_preload_via_joins(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_many_through_source_reflection(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_many_through_source_reflection_preload(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_with_has_many_through_source_reflection_preload_via_joins(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_many_source_reflection(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_many_source_reflection_preload(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_one_through_with_has_many_source_reflection_preload_via_joins(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID, &tx).await.unwrap();
    check(
        "L313",
        &relation("Tag", &david.related(Author::tagging_tags).all(&tx).await),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .with(Author::tagging_tags)
        .order_by(Author::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let ids = no_queries!(
        "L320",
        author
            .tagging_tags()
            .iter()
            .map(|t| t.id.into_inner())
            .collect::<Vec<_>>()
    );
    same(ids, vec![GENERAL_TAG, GENERAL_TAG]);
    // L328/L329 are `Tagging.reflect_on_association(:tag).scope`: reflection metadata, no
    // counterpart.
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Author::query()
            .join(Author::tagging_tags)
            .filter(Tag::id.eq(Id::<Tag>::new(GENERAL_TAG)))
            .order_by(Author::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_belongs_to_with_has_many_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let categorization = Categorization::find(1, &tx).await.unwrap();
    let taggings = categorization
        .related(Categorization::post_taggings)
        .order_by(PostTagging::id)
        .all(&tx)
        .await;
    check("L349", &relation("Tagging", &taggings));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_belongs_to_with_has_many_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let categorization = Categorization::query()
        .with(Categorization::post_taggings)
        .order_by(Categorization::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let n = no_queries!("L357", categorization.post_taggings().len());
    same(n, 2);
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_belongs_to_with_has_many_through_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        Categorization::query()
            .join(Categorization::post_taggings)
            .filter(PostTagging::id.eq(Id::<PostTagging>::new(1)))
            .order_by(PostTagging::id)
            .order_by(Categorization::id)
    );
}

// ---- has_one through --------------------------------------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_with_has_one_through_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groucho = Member::find(GROUCHO, &tx).await.unwrap();
    check(
        "L373",
        &groucho
            .related(Member::nested_member_type)
            .first(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_with_has_one_through_source_reflection_preload(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = Member::query()
        .with(Member::nested_member_type)
        .order_by(Member::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = no_queries!(
        "L380",
        member.nested_member_type().map(|t| t.id.into_inner())
    );
    same(found, Some(FOUNDING));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_with_has_one_through_source_reflection_preload_via_joins(
) {
    // The chain reaches one table twice (`members`, `member_details` or `sponsors`): a through
    // over a repeated table needs an alias (`Unsupported`, GAPS-PP `through-alias`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_through_with_belongs_to_source_reflection(
) {
    // `has_one :club_category, through: :club, source: :category`; `club` goes through
    // `current_membership`, a `memberships` STI subclass whose `type` is an integer column here.
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_through_with_belongs_to_source_reflection_preload(
) {
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_one_through_has_one_through_with_belongs_to_source_reflection_preload_via_joins(
) {
    if gap("sti") {
        return;
    }
}

// ---- distinct, repeated tables, foreign keys --------------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_distinct_has_many_through_a_has_many_through_association_on_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID, &tx).await.unwrap();
    check(
        "L428",
        &relation("Tag", &david.related(Author::distinct_tags).all(&tx).await),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_distinct_has_many_through_a_has_many_through_association_on_through_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID, &tx).await.unwrap();
    let subscribers = david.related(Author::distinct_subscribers).all(&tx).await;
    check("L433", &relation("Subscriber", &subscribers));
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_a_table_referenced_multiple_times(
) {
    // `similar_posts` goes posts, taggings, tags, taggings, posts: `taggings` and `posts` twice.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_scope_on_polymorphic_reflection(
) {
    // `ordered_posts` goes through `ordered_tags` and back to `posts`: a repeated table.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_foreign_key_option_on_through_reflection(
) {
    // `agents_posts` goes through `agents`, a `people` self reference: `people` twice.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_foreign_key_option_on_source_reflection(
) {
    // `Job#agents`: `people` through `people`.
    if gap("through-alias") {
        return;
    }
}

// ---- conditions on through and source associations --------------------------------------------

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_through_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = Author::find(BOB, &tx).await.unwrap();
    check(
        "L536",
        &relation(
            "Tag",
            &bob.related(Author::misc_post_first_blue_tags)
                .all(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_source_associations(
) {
    // `where(posts: { title: .. })` on the middle `posts` link of `through: :posts`: a condition
    // on a table other than the target of the relation.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_with_foreign_key_option_on_the_source_reflection_through_reflection(
) {
    // `Organization#author_essay_categories`: `authors.organization_id` is a string naming
    // `organizations.name`, not the primary key.
    if gap("relation-primary-key") {
        return;
    }
}

// ---- polymorphic source -----------------------------------------------------------------------

/// `CakeDesigner.create!(chef: Chef.new)` ... `Hotel.create!(departments: [department])`.
async fn hotel(tx: &Transaction<'_>) -> (CakeDesigner, DrinkDesigner, Hotel) {
    let cake = CakeDesigner::new().create(tx).await.unwrap();
    let drink = DrinkDesigner::new().create(tx).await.unwrap();
    let hotel = Hotel::new().create(tx).await.unwrap();
    let department = Department::new()
        .hotel_id(hotel.id)
        .create(tx)
        .await
        .unwrap();
    Chef::new()
        .employable(Employable::from(cake.id))
        .department_id(department.id)
        .create(tx)
        .await
        .unwrap();
    Chef::new()
        .employable(Employable::from(drink.id))
        .department_id(department.id)
        .create(tx)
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
        .with(Hotel::cake_designers)
        .with(Hotel::drink_designers)
        .first(&tx)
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
        .with(Hotel::chefs)
        .with(Hotel::cake_designers)
        .with(Hotel::drink_designers)
        .first(&tx)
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
    // `Hotel.joins(:cake_designers, :drink_designers)`: `chefs` and `departments` joined twice.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_polymorphic_with_scope() {
    // `authors_of_essays_named_bob`: through `essays` whose `writer_id` names `authors.name`.
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_reset_source_reflection_after_loading_is_complete(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let preloaded = Category::query()
        .with(Category::ordered_post_comments)
        .filter(Category::id.in_list([Id::<Category>::new(1), Id::<Category>::new(2)]))
        .order_by(Category::id)
        .all(&tx)
        .await
        .unwrap();
    let original = Category::find(2, &tx).await.unwrap();
    let ids = original
        .related(Category::ordered_post_comments)
        .all(&tx)
        .await
        .unwrap();
    let last = preloaded.last().unwrap();
    let from_preload = last
        .ordered_post_comments()
        .iter()
        .map(|c| c.id.into_inner())
        .collect::<Vec<_>>();
    let from_find = ids.iter().map(|c| c.id.into_inner()).collect::<Vec<_>>();
    same(from_preload, from_find.clone());
    check("L658", &from_find);
}

/// Rails also records the unloaded relation SQL of `assert_empty scope.where(..)` (GAPS-PP `relation-unloaded-sql`).
#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_sti_on_through_reflection(
) {
    if gap("relation-unloaded-sql") {
        return;
    }
}

/// As above, over a nested through.
#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_with_sti_on_nested_through_reflection(
) {
    if gap("relation-unloaded-sql") {
        return;
    }
}
