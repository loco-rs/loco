//! Unit HB (D218): `reflection_test.rb` over the typed `RelationInfo` of a relation marker, and the
//! habtm / collection rows of the other association files. A Rails reflection is
//! `RelationInfo::describe(Model::relation)`: `klass` is `target`, `table_name` `target_table`,
//! `foreign_key`, `association_primary_key`, `active_record_primary_key` and `join_table` the
//! link's columns; a `refute_predicate` records the negation.
#![allow(non_snake_case)]
use loco_orm::habtm_join_table;
use loco_orm::load::chain_of;
use loco_orm::RelationInfo;
use loco_orm_conformance::ar::assoc::f1::Comment;
use loco_orm_conformance::ar::assoc::hb::*;
use loco_orm_conformance::ar::assoc::n1;
use loco_orm_conformance::ar::assoc::n1::Hotel;
use loco_orm_conformance::ar::assoc::s1;
use loco_orm_conformance::ar::ht::{HtPost, HtTag};
use loco_orm_conformance::fixtures::{
    authors, categories as cat, comments, developers, posts as post_fx,
};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

fn info<R: loco_orm::Relation>(r: R) -> RelationInfo {
    RelationInfo::describe(r)
}

#[tokio::test]
async fn reflection__test_has_many_reflection() {
    let _cx = Cx::new(&[]).await;
    check("L277", &Reflected(info(Firm::clients)));
    check("L279", &Class(info(Firm::clients).target));
    check("L280", &info(Firm::clients).target_table);
    check("L282", &Class(info(Firm::clients_of_firm).target));
    check("L283", &info(Firm::clients_of_firm).target_table);
}

#[tokio::test]
async fn reflection__test_has_one_reflection() {
    let _cx = Cx::new(&[]).await;
    check("L288", &Reflected(info(Firm::account)));
    check("L290", &Class(info(Firm::account).target));
    check("L291", &info(Firm::account).target_table);
}

#[tokio::test]
async fn reflection__test_belongs_to_inferred_foreign_key_from_assoc_name() {
    let _cx = Cx::new(&[]).await;
    check("L296", &info(Company::foo).foreign_key);
    check("L298", &info(Company::bar).foreign_key);
    check("L300", &info(Company::baz).foreign_key);
}

#[tokio::test]
async fn reflection__test_has_and_belongs_to_many_reflection() {
    let _cx = Cx::new(&[]).await;
    check("L354", &Sym::new(info(Category::posts).kind));
    check("L355", &Sym::new(info(Category::posts).name));
}

#[tokio::test]
async fn reflection__test_has_many_through_reflection() {
    let _cx = Cx::new(&[]).await;
    check("L359", &Class(through_class(&info(Subscriber::books))));
}

fn through_class(r: &RelationInfo) -> &'static str {
    if r.through {
        "ActiveRecord::Reflection::ThroughReflection"
    } else {
        "ActiveRecord::Reflection::AssociationReflection"
    }
}

#[tokio::test]
async fn reflection__test_chain() {
    let _cx = Cx::new(&[]).await;
    check(
        "L370",
        &Reflections(chain_of(Organization::author_essay_categories)),
    );
}

#[tokio::test]
async fn reflection__test_nested() {
    let _cx = Cx::new(&[]).await;
    check("L435", &!info(Author::comments).nested);
    check("L436", &info(Author::tags).nested);
    check("L440", &info(Category::post_comments).nested);
}

#[tokio::test]
async fn reflection__test_association_primary_key() {
    let _cx = Cx::new(&[]).await;
    check("L445", &info(Author::posts).association_primary_key);
    check("L446", &info(Author::essay).association_primary_key);
    check("L447", &info(Essay::writer).association_primary_key);
    check("L450", &info(Author::subscribers).association_primary_key);
    check(
        "L451",
        &info(Author::essay_category).association_primary_key,
    );
    check(
        "L452",
        &info(Author::tags_with_primary_key).association_primary_key,
    );
}

#[tokio::test]
async fn reflection__test_active_record_primary_key() {
    let _cx = Cx::new(&[]).await;
    check(
        "L466",
        &info(Subscriber::subscriptions).active_record_primary_key,
    );
    check("L467", &info(Author::essay).active_record_primary_key);
}

#[tokio::test]
async fn reflection__test_collection_association() {
    let _cx = Cx::new(&[]).await;
    check("L488", &info(Pirate::birds).collection);
    check("L489", &info(Pirate::parrots).collection);
    check("L491", &!info(Pirate::ship).collection);
    check("L492", &!info(Ship::pirate).collection);
}

#[tokio::test]
async fn reflection__test_foreign_key() {
    let _cx = Cx::new(&[]).await;
    check("L521", &info(Author::posts).foreign_key);
    check("L522", &info(Post::categorizations).foreign_key);
    check("L523", &info(FirstPost::comment_with_inverse).foreign_key);
}

#[tokio::test]
async fn reflection__test_foreign_key_is_inferred_from_model_name() {
    let _cx = Cx::new(&[]).await;
    check("L527", &info(Post::comments).foreign_key);
}

#[tokio::test]
async fn reflection__test_symbol_for_class_name() {
    let _cx = Cx::new(&[]).await;
    check(
        "L531",
        &Class(info(Firm::unsorted_clients_with_symbol).target),
    );
}

#[tokio::test]
async fn reflection__test_join_table() {
    let _cx = Cx::new(&[]).await;
    check("L554", &habtm_join_table("categories", "products"));
    check("L559", &habtm_join_table("products", "categories"));
}

#[tokio::test]
async fn reflection__test_join_table_with_common_prefix() {
    let _cx = Cx::new(&[]).await;
    check(
        "L569",
        &habtm_join_table("catalog_categories", "catalog_products"),
    );
    check(
        "L574",
        &habtm_join_table("catalog_products", "catalog_categories"),
    );
}

#[tokio::test]
async fn reflection__test_join_table_with_different_prefix() {
    let _cx = Cx::new(&[]).await;
    check(
        "L584",
        &habtm_join_table("catalog_categories", "content_pages"),
    );
    check(
        "L589",
        &habtm_join_table("content_pages", "catalog_categories"),
    );
}

#[tokio::test]
async fn reflection__test_join_table_can_be_overridden() {
    let _cx = Cx::new(&[]).await;
    check("L599", &info(Category::products).join_table);
    check("L604", &info(Product::categories).join_table);
}

#[tokio::test]
async fn reflection__test_reflect_on_association_accepts_symbols() {
    let _cx = Cx::new(&[]).await;
    check(
        "L629/0:assert_equal",
        &Sym::new(info(Hotel::departments).name),
    );
}

const EAGER_FIXTURES: &[&str] = &["posts", "categories", "categories_posts", "categorizations"];

/// A Rails `post.categories`, in id order: `{__relation, records}`.
fn categories_of(categories: &[s1::Category]) -> serde_json::Value {
    let mut rows = categories.to_vec();
    rows.sort_by_key(|c| *c.id.get());
    serde_json::json!({ "__relation": "Category", "records": rows.ser() })
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_and_belongs_to_many_and_limit() {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let posts = s1::Post::query()
        .with(s1::Post::categories)
        .order_by(s1::Post::id)
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    check("L754", &posts.len());
    check("L755", &posts[0].categories().len());
    check("L756", &posts[1].categories().len());
    check("L757", &posts[2].categories().len());
    check("L758", &categories_of(posts[0].categories()));
    check("L759", &categories_of(posts[1].categories()));
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_habtm() {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let posts = s1::Post::query()
        .with(s1::Post::categories)
        .order_by(s1::Post::id)
        .all(&tx)
        .await
        .unwrap();
    check("L818", &posts[0].categories().len());
    check("L819", &posts[1].categories().len());
    check("L820", &posts[2].categories().len());
    check("L821", &categories_of(posts[0].categories()));
    check("L822", &categories_of(posts[1].categories()));
}

const NESTED_FIXTURES: &[&str] = &[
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

fn rel<T: Ser + Clone>(class: &str, rows: &[T]) -> serde_json::Value {
    serde_json::json!({ "__relation": class, "records": rows.to_vec().ser() })
}

/// The `joins` half of `assert_includes_and_joins_equal` (one statement, `order(:id)`, `uniq`):
/// `L665` is its statement count and `L666` its rows; the `includes` half is an eager-load over
/// a JOIN (GAPS-PP `eager-load-join`) and is left out, as in the other nested-through ports.
macro_rules! joins_equal {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all($tx)).await;
        check("L665", &sql.statements.len());
        let mut rows = rows.unwrap();
        rows.dedup_by_key(|r| r.id);
        check("L666", &rows);
    }};
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_and_belongs_to_many_source_reflection(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let bob = HabtmAuthor::find(authors::BOB, &tx).await.unwrap();
    let rows = bob
        .related(HabtmAuthor::post_categories)
        .order_by(n1::Category::id)
        .all(&tx)
        .await
        .unwrap();
    check("L230", &rel("Category", &rows));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_and_belongs_to_many_source_reflection_preload(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = HabtmAuthor::query()
        .with(HabtmAuthor::post_categories)
        .order_by(HabtmAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    let mut cats = authors[2].post_categories().to_vec();
    cats.sort_by_key(|c| c.id);
    check("L237/0:assert_equal", &cats.ser());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_and_belongs_to_many_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        HabtmAuthor::query()
            .join(HabtmAuthor::post_categories)
            .filter(n1::Category::id.eq(Id::<n1::Category>::new(cat::COOKING)))
            .order_by(HabtmAuthor::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_and_belongs_to_many_with_has_many_source_reflection(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let technology = n1::Category::find(cat::TECHNOLOGY, &tx).await.unwrap();
    let rows = technology
        .related(n1::Category::post_comments)
        .order_by(Comment::id)
        .all(&tx)
        .await
        .unwrap();
    check("L258", &rel("Comment", &rows));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_and_belongs_to_many_with_has_many_source_reflection_preload(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let categories = n1::Category::query()
        .with(n1::Category::post_comments)
        .order_by(n1::Category::id)
        .all(&tx)
        .await
        .unwrap();
    let mut comments = categories[1].post_comments().to_vec();
    comments.sort_by_key(|c| c.id);
    check("L266/0:assert_equal", &comments.ser());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_and_belongs_to_many_with_has_many_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        n1::Category::query()
            .join(n1::Category::post_comments)
            .filter(Comment::id.eq(Id::<Comment>::new(comments::MORE_GREETINGS)))
            .order_by(n1::Category::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_habtm_source_reflection(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let bob = HabtmAuthor::find(authors::BOB, &tx).await.unwrap();
    let rows = bob
        .related(HabtmAuthor::category_post_comments)
        .order_by(Comment::id)
        .all(&tx)
        .await
        .unwrap();
    check("L287", &rel("Comment", &rows));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_habtm_source_reflection_preload(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = HabtmAuthor::query()
        .with(HabtmAuthor::category_post_comments)
        .order_by(HabtmAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    let mut comments = authors[2].category_post_comments().to_vec();
    comments.sort_by_key(|c| c.id);
    check("L294/0:assert_equal", &comments.ser());
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_habtm_source_reflection_preload_via_joins(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    joins_equal!(
        &tx,
        HabtmAuthor::query()
            .join(HabtmAuthor::category_post_comments)
            .filter(Comment::id.eq(Id::<Comment>::new(comments::DOES_IT_HURT)))
            .order_by(HabtmAuthor::id)
    );
}

// ---- extension_test.rb: an association extension is a trait implemented for the proxy -----------

const EXTENSION_FIXTURES: &[&str] = &[
    "projects",
    "developers",
    "developers_projects",
    "comments",
    "posts",
];

#[tokio::test]
async fn associations__extension__test_extension_on_has_many() {
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = ExtPost::find(post_fx::WELCOME, &tx).await.unwrap();
    let newest = welcome
        .assoc(ExtPost::comments)
        .find_most_recent(&tx)
        .await
        .unwrap();
    check("L15", &newest);
}

#[tokio::test]
async fn associations__extension__test_extension_on_habtm() {
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let david = ExtDeveloper::find(developers::DAVID, &tx).await.unwrap();
    let newest = david
        .assoc(ExtDeveloper::projects)
        .find_most_recent(&tx)
        .await
        .unwrap();
    check("L19", &newest);
}

#[tokio::test]
async fn associations__extension__test_named_extension_on_habtm() {
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let david = ExtDeveloper::find(developers::DAVID, &tx).await.unwrap();
    let newest = david
        .assoc(ExtDeveloper::projects_extended_by_name)
        .find_most_recent(&tx)
        .await
        .unwrap();
    check("L23", &newest);
}

#[tokio::test]
async fn associations__extension__test_named_two_extensions_on_habtm() {
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let david = ExtDeveloper::find(developers::DAVID, &tx).await.unwrap();
    let proxy = david.assoc(ExtDeveloper::projects_extended_by_name_twice);
    check("L27", &proxy.find_most_recent(&tx).await.unwrap());
    check("L28", &proxy.find_least_recent(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__extension__test_named_extension_and_block_on_habtm() {
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let david = ExtDeveloper::find(developers::DAVID, &tx).await.unwrap();
    let proxy = david.assoc(ExtDeveloper::projects_extended_by_name_and_block);
    check("L32", &proxy.find_most_recent(&tx).await.unwrap());
    check("L33", &proxy.find_least_recent(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_extend_option() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let eponine = DeveloperWithExtendOption::new()
        .name("Eponine")
        .create(&tx)
        .await
        .unwrap();
    check(
        "L613",
        &eponine
            .assoc(DeveloperWithExtendOption::projects)
            .category(),
    );
}

// ---- join_model_test.rb: deleting from a has_many :through ------------------------------------

const JOIN_MODEL_FIXTURES: &[&str] = &["tags", "taggings", "posts"];

/// `posts(:thinking)`.
const THINKING: i64 = 2;

async fn tags_of(post: &HtPost, tx: &Transaction<'_>) -> Vec<HtTag> {
    post.related(HtPost::tags)
        .order_by(HtTag::id)
        .all(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__join_model__test_delete_associate_when_deleting_from_has_many_through() {
    let cx = Cx::new(JOIN_MODEL_FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(THINKING, &tx).await.unwrap();
    let tag = HtTag::new().name("doomed").create(&tx).await.unwrap();
    post.assoc(HtPost::tags).push(&tag, &tx).await.unwrap();
    check(
        "L578",
        &post.related(HtPost::taggings).count(&tx).await.unwrap(),
    );
    check(
        "L579",
        &post.related(HtPost::tags).count(&tx).await.unwrap(),
    );
    check("L580", &tags_of(&post, &tx).await.ser());
    let removed = post.assoc(HtPost::tags).delete(&tag, &tx).await.unwrap();
    let deleted = if removed == 1 { vec![tag] } else { Vec::new() };
    check("L582", &deleted.ser());
    check(
        "L583",
        &post.related(HtPost::tags).count(&tx).await.unwrap(),
    );
    check(
        "L584",
        &post.related(HtPost::tags).count(&tx).await.unwrap(),
    );
    check(
        "L585",
        &post.related(HtPost::taggings).count(&tx).await.unwrap(),
    );
    check("L586", &tags_of(&post, &tx).await.ser());
}

#[tokio::test]
async fn associations__join_model__test_delete_associate_when_deleting_from_has_many_through_with_multiple_tags(
) {
    let cx = Cx::new(JOIN_MODEL_FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(THINKING, &tx).await.unwrap();
    let doomed = HtTag::new().name("doomed").create(&tx).await.unwrap();
    let doomed2 = HtTag::new().name("doomed2").create(&tx).await.unwrap();
    let quaked = HtTag::new().name("quaked").create(&tx).await.unwrap();
    post.assoc(HtPost::tags).push(&doomed, &tx).await.unwrap();
    post.assoc(HtPost::tags).push(&doomed2, &tx).await.unwrap();
    check(
        "L597",
        &post.related(HtPost::tags).count(&tx).await.unwrap(),
    );
    let mut deleted = Vec::new();
    for tag in [doomed, doomed2, quaked] {
        post.assoc(HtPost::tags).delete(&tag, &tx).await.unwrap();
        deleted.push(tag);
    }
    check("L599", &deleted.ser());
    check(
        "L600",
        &post.related(HtPost::tags).count(&tx).await.unwrap(),
    );
    check(
        "L601",
        &post.related(HtPost::tags).count(&tx).await.unwrap(),
    );
    check("L602", &tags_of(&post, &tx).await.ser());
}

// ---- habtm over students and lessons --------------------------------------------------------------

#[tokio::test]
async fn habtm_destroy_order__test_should_not_raise_error_if_have_foreign_key_in_the_join_table() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let student = HbStudent::new()
        .name("Ben Bitdiddle")
        .create(&tx)
        .await
        .unwrap();
    let lesson = HbLesson::new().name("SICP").create(&tx).await.unwrap();
    lesson
        .assoc(HbLesson::students)
        .push(&student, &tx)
        .await
        .unwrap();
    student.clone().delete(&tx).await.unwrap();
    check("L26", &student);
}

#[tokio::test]
async fn associations__eager__test_deep_including_through_habtm() {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let posts = DeepPost::query()
        .with(DeepPost::categories.with(DeepCategory::categorizations))
        .order_by(DeepPost::id)
        .all(&tx)
        .await
        .unwrap();
    let mut first = posts[0].categories().to_vec();
    first.sort_by_key(|c| c.id);
    let mut second = posts[1].categories().to_vec();
    second.sort_by_key(|c| c.id);
    check("L1377/0:assert_equal", &first[0].categorizations().len());
    check("L1378/0:assert_equal", &first[1].categorizations().len());
    check("L1379/0:assert_equal", &second[0].categorizations().len());
}

#[tokio::test]
async fn associations__eager__test_associations_with_extensions_are_not_instance_dependent() {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = HabtmAuthor::query()
        .with(HabtmAuthor::posts)
        .order_by(HabtmAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    let authors: Vec<HabtmAuthor> = authors.iter().map(|a| (**a).clone()).collect();
    check("L1550", &authors.ser());
}
