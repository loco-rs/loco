//! Unit HB (D218): `reflection_test.rb` over the typed `RelationInfo` of a relation marker, and the
//! habtm / collection rows of the other association files. A Rails reflection is
//! `RelationInfo::describe(Model::relation)`: `klass` is `target`, `table_name` `target_table`,
//! `foreign_key`, `association_primary_key`, `active_record_primary_key` and `join_table` the
//! link's columns; a `refute_predicate` records the negation.
#![allow(non_snake_case)]
use loco_orm::load::chain_of;
use loco_orm::{RelColumn, RelationInfo};
use loco_orm_conformance::ar::assoc::a2;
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
use loco_orm_conformance::oracle::{check_held, check_passes, known_gap, Dialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use std::sync::atomic::Ordering;

/// `assert_no_queries { .. }` at `key`: reading what was loaded sends no statement.
async fn no_queries<T>(key: &str, read: impl FnOnce() -> T) -> T {
    let (value, sql) = capture(async { read() }).await;
    check_held(key, &["assert_no_queries"], sql.statements.is_empty());
    value
}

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
    check("L296", &info(Company::foo).foreign_key.map(RelColumn::name));
    check("L298", &info(Company::bar).foreign_key.map(RelColumn::name));
    check("L300", &info(Company::baz).foreign_key.map(RelColumn::name));
}

#[tokio::test]
async fn reflection__test_has_and_belongs_to_many_reflection() {
    let _cx = Cx::new(&[]).await;
    check("L354", &Sym::new(info(Category::posts).kind));
    let habtm = |r: &RelationInfo| r.kind == "has_and_belongs_to_many";
    let first = Category::relation_infos().into_iter().find(habtm);
    check("L355", &first.map(|r| Sym::new(r.name)));
}

#[tokio::test]
async fn reflection__test_reflections_should_return_keys_as_strings() {
    let _cx = Cx::new(&[]).await;
    // Every reflection is found again by the text of its name.
    let all = Category::relation_infos();
    let by_text = |name: String| all.iter().any(|r| r.name == name);
    check_passes(
        "L350",
        by_text("posts".to_owned()) && all.iter().all(|r| by_text(r.name.to_string())),
    );
}

#[tokio::test]
async fn reflection__test_reflect_on_association_accepts_strings() {
    let _cx = Cx::new(&[]).await;
    let by_name = |name: &str| Hotel::relation_infos().into_iter().find(|r| r.name == name);
    let found = by_name("departments").map(|r| Sym::new(r.name));
    check("L635/0:assert_equal", &found);
}

#[tokio::test]
async fn reflection__test_has_many_through_reflection() {
    let _cx = Cx::new(&[]).await;
    check("L359", &Class(through_class(&info(Subscriber::books))));
}

const fn through_class(r: &RelationInfo) -> &'static str {
    if r.through {
        "ActiveRecord::Reflection::ThroughReflection"
    } else {
        "ActiveRecord::Reflection::AssociationReflection"
    }
}

#[tokio::test]
async fn reflection__test_chain() {
    // `Organization.reflect_on_association(:author_essay_categories).chain`: the through
    // reflection, then each source reflection; the oracle keeps their names.
    let _cx = Cx::new(&[]).await;
    let chain: Vec<&str> = chain_of(Organization::author_essay_categories)
        .iter()
        .map(|r| r.name)
        .collect();
    check("L370", &chain);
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
    check(
        "L445",
        &info(Author::posts)
            .association_primary_key
            .map(RelColumn::name),
    );
    check(
        "L446",
        &info(Author::essay)
            .association_primary_key
            .map(RelColumn::name),
    );
    check(
        "L447",
        &info(Essay::writer)
            .association_primary_key
            .map(RelColumn::name),
    );
    check(
        "L450",
        &info(Author::subscribers)
            .association_primary_key
            .map(RelColumn::name),
    );
    check(
        "L451",
        &info(Author::essay_category)
            .association_primary_key
            .map(RelColumn::name),
    );
    check(
        "L452",
        &info(Author::tags_with_primary_key)
            .association_primary_key
            .map(RelColumn::name),
    );
}

#[tokio::test]
async fn reflection__test_active_record_primary_key() {
    let _cx = Cx::new(&[]).await;
    check(
        "L466",
        &info(Subscriber::subscriptions)
            .active_record_primary_key
            .map(RelColumn::name),
    );
    check(
        "L467",
        &info(Author::essay)
            .active_record_primary_key
            .map(RelColumn::name),
    );
}

#[tokio::test]
async fn reflection__test_collection_association() {
    let _cx = Cx::new(&[]).await;
    check("L488", &info(Pirate::birds).collection);
    check("L489", &info(Pirate::parrots).collection);
    check("L491", &!info(Pirate::ship).collection);
    check("L492", &!info(Ship::pirate).collection);
}

/// `Author`: `has_many :posts`, whose key is inferred.
mod inferred {
    use loco_orm_conformance::prelude::*;

    #[model(table_name = "authors")]
    #[has_many(posts: super::Post)]
    pub struct Author {
        pub id: Id<Author>,
    }
}

#[tokio::test]
async fn reflection__test_foreign_key() {
    let _cx = Cx::new(&[]).await;
    check(
        "L521",
        &info(inferred::Author::posts)
            .foreign_key
            .map(RelColumn::name),
    );
    check(
        "L522",
        &info(Post::categorizations).foreign_key.map(RelColumn::name),
    );
    check(
        "L523",
        &info(FirstPost::comment_with_inverse)
            .foreign_key
            .map(RelColumn::name),
    );
}

#[model(table_name = "posts", model_name = "Post")]
#[has_many(comments: Comment)]
pub struct PostRecord {
    pub id: Id<PostRecord>,
}

#[tokio::test]
async fn reflection__test_foreign_key_is_inferred_from_model_name() {
    // `PostRecord` answers `Post` as its `model_name`.
    let _cx = Cx::new(&[]).await;
    check(
        "L527",
        &info(PostRecord::comments).foreign_key.map(RelColumn::name),
    );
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
    check("L554", &info(JtProduct::categories).join_table);
    check("L559", &info(JtCategory::products).join_table);
}

#[tokio::test]
async fn reflection__test_join_table_with_common_prefix() {
    let _cx = Cx::new(&[]).await;
    check("L569", &info(PrefixProduct::categories).join_table);
    check("L574", &info(PrefixCategory::products).join_table);
}

#[tokio::test]
async fn reflection__test_join_table_with_different_prefix() {
    let _cx = Cx::new(&[]).await;
    check("L584", &info(ContentPage::categories).join_table);
    check("L589", &info(CatalogCategory::pages).join_table);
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
        .includes(s1::Post::categories)
        .order(s1::Post::id)
        .limit(3)
        .all()
        .on(&tx)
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
        .includes(s1::Post::categories)
        .order(s1::Post::id)
        .all()
        .on(&tx)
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

/// The `includes` half of `assert_includes_and_joins_equal`: `.eager_load(..)` over a LEFT JOIN, one
/// statement (`L668`) and the parents deduped (`L669`).
macro_rules! includes_equal {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all().on($tx)).await;
        check("L668", &sql.statements.len());
        let mut rows: Vec<_> = rows.unwrap().iter().map(|r| (**r).clone()).collect();
        rows.dedup_by_key(|r| r.id);
        check("L669", &rows);
    }};
}

/// The `joins` half of `assert_includes_and_joins_equal` (one statement, `order(:id)`, `uniq`):
/// `L665` is its statement count and `L666` its rows.
macro_rules! joins_equal {
    ($tx:expr, $query:expr) => {{
        let (rows, sql) = capture($query.all().on($tx)).await;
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
    let bob = HabtmAuthor::find(authors::BOB).on(&tx).await.unwrap();
    let rows = bob
        .related(HabtmAuthor::post_categories)
        .order(n1::Category::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L230", &rel("Category", &rows));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_and_belongs_to_many_source_reflection_preload(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    // `HabtmAuthor.includes(post_categories).third`: the row at that place alone, and its preload.
    let (author, sql) = capture(
        HabtmAuthor::query()
            .includes(HabtmAuthor::post_categories)
            .offset(2)
            .first()
            .on(&tx),
    )
    .await;
    check("L234", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let mut cats = no_queries("L237", || author.post_categories().to_vec()).await;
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
            .joins(HabtmAuthor::post_categories)
            .filter(n1::Category::id.eq(Id::<n1::Category>::new(cat::COOKING)))
            .order(HabtmAuthor::id)
    );
    includes_equal!(
        &tx,
        HabtmAuthor::query()
            .eager_load(HabtmAuthor::post_categories)
            .filter(n1::Category::id.eq(Id::<n1::Category>::new(cat::COOKING)))
            .order(HabtmAuthor::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_and_belongs_to_many_with_has_many_source_reflection(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let technology = n1::Category::find(cat::TECHNOLOGY).on(&tx).await.unwrap();
    let rows = technology
        .related(n1::Category::post_comments)
        .order(Comment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L258", &rel("Comment", &rows));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_and_belongs_to_many_with_has_many_source_reflection_preload(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    // `Category.includes(post_comments).second`: the row at that place alone, and its preload.
    let (category, sql) = capture(
        n1::Category::query()
            .includes(n1::Category::post_comments)
            .offset(1)
            .first()
            .on(&tx),
    )
    .await;
    check("L263", &sql.statements.len());
    let category = category.unwrap().unwrap();
    let mut comments = no_queries("L266", || category.post_comments().to_vec()).await;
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
            .joins(n1::Category::post_comments)
            .filter(Comment::id.eq(Id::<Comment>::new(comments::MORE_GREETINGS)))
            .order(n1::Category::id)
    );
    includes_equal!(
        &tx,
        n1::Category::query()
            .eager_load(n1::Category::post_comments)
            .filter(Comment::id.eq(Id::<Comment>::new(comments::MORE_GREETINGS)))
            .order(n1::Category::id)
    );
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_habtm_source_reflection(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    let bob = HabtmAuthor::find(authors::BOB).on(&tx).await.unwrap();
    let rows = bob
        .related(HabtmAuthor::category_post_comments)
        .order(Comment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L287", &rel("Comment", &rows));
}

#[tokio::test]
async fn associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_habtm_source_reflection_preload(
) {
    let cx = Cx::new(NESTED_FIXTURES).await;
    let tx = cx.tx().await;
    // `HabtmAuthor.includes(category_post_comments).third`: the row at that place alone, and its preload.
    let (author, sql) = capture(
        HabtmAuthor::query()
            .includes(HabtmAuthor::category_post_comments)
            .offset(2)
            .first()
            .on(&tx),
    )
    .await;
    check("L291", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let mut comments = no_queries("L294", || author.category_post_comments().to_vec()).await;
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
            .joins(HabtmAuthor::category_post_comments)
            .filter(Comment::id.eq(Id::<Comment>::new(comments::DOES_IT_HURT)))
            .order(HabtmAuthor::id)
    );
    includes_equal!(
        &tx,
        HabtmAuthor::query()
            .eager_load(HabtmAuthor::category_post_comments)
            .filter(Comment::id.eq(Id::<Comment>::new(comments::DOES_IT_HURT)))
            .order(HabtmAuthor::id)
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
    let welcome = ExtPost::find(post_fx::WELCOME).on(&tx).await.unwrap();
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
    let david = ExtDeveloper::find(developers::DAVID).on(&tx).await.unwrap();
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
    let david = ExtDeveloper::find(developers::DAVID).on(&tx).await.unwrap();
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
    let david = ExtDeveloper::find(developers::DAVID).on(&tx).await.unwrap();
    let proxy = david.assoc(ExtDeveloper::projects_extended_by_name_twice);
    check("L27", &proxy.find_most_recent(&tx).await.unwrap());
    check("L28", &proxy.find_least_recent(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__extension__test_named_extension_and_block_on_habtm() {
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let david = ExtDeveloper::find(developers::DAVID).on(&tx).await.unwrap();
    let proxy = david.assoc(ExtDeveloper::projects_extended_by_name_and_block);
    check("L32", &proxy.find_most_recent(&tx).await.unwrap());
    check("L33", &proxy.find_least_recent(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_extend_option() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let eponine = DeveloperWithExtendOption::new()
        .set(DeveloperWithExtendOption::name, "Eponine")
        .create()
        .on(&tx)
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

/// A fact the Rails assertion only implies (an unlink that left a join row would fail the next
/// read): the port stops when it does not hold.
fn must(what: &str, holds: bool) {
    if !holds {
        panic!("{what}");
    }
}

/// `posts(:thinking)`.
const THINKING: i64 = 2;

async fn tags_of(post: &HtPost, tx: &Transaction<'_>) -> Vec<HtTag> {
    post.related(HtPost::tags)
        .order(HtTag::id)
        .all()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__join_model__test_delete_associate_when_deleting_from_has_many_through() {
    let cx = Cx::new(JOIN_MODEL_FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(THINKING).on(&tx).await.unwrap();
    let tag = HtTag::new()
        .set(HtTag::name, "doomed")
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(HtPost::tags).push(&tag).on(&tx).await.unwrap();
    check(
        "L578",
        &post
            .related(HtPost::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L579",
        &post.related(HtPost::tags).count().on(&tx).await.unwrap(),
    );
    let with_doomed = tags_of(&post, &tx).await;
    check("L580", &with_doomed.ser());
    let unlinked = post.assoc(HtPost::tags).delete(&tag).on(&tx).await.unwrap();
    must("one join row was deleted", unlinked == 1);
    let remaining = tags_of(&post, &tx).await;
    let mut removed = Vec::new();
    for before in with_doomed {
        if !remaining.iter().any(|t| t.id == before.id) {
            removed.push(before);
        }
    }
    check("L582", &removed.ser());
    check("L583", &remaining.len());
    check(
        "L584",
        &post.related(HtPost::tags).count().on(&tx).await.unwrap(),
    );
    check(
        "L585",
        &post
            .related(HtPost::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L586", &remaining.ser());
}

#[tokio::test]
async fn associations__join_model__test_delete_associate_when_deleting_from_has_many_through_with_multiple_tags(
) {
    let cx = Cx::new(JOIN_MODEL_FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(THINKING).on(&tx).await.unwrap();
    let doomed = HtTag::new()
        .set(HtTag::name, "doomed")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let doomed2 = HtTag::new()
        .set(HtTag::name, "doomed2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let quaked = HtTag::new()
        .set(HtTag::name, "quaked")
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(HtPost::tags)
        .push(&doomed)
        .on(&tx)
        .await
        .unwrap();
    post.assoc(HtPost::tags)
        .push(&doomed2)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L597",
        &post.related(HtPost::tags).count().on(&tx).await.unwrap(),
    );
    let all = [doomed, doomed2, quaked];
    post.assoc(HtPost::tags)
        .delete_ids(all.iter().map(|tag| tag.id))
        .on(&tx)
        .await
        .unwrap();
    // `delete(*records)` answers the records it was given once none of them is linked any more.
    let remaining = tags_of(&post, &tx).await;
    let mut deleted = Vec::new();
    for tag in all {
        if !remaining.iter().any(|t| t.id == tag.id) {
            deleted.push(tag);
        }
    }
    check("L599", &deleted.ser());
    check(
        "L600",
        &post.related(HtPost::tags).count().on(&tx).await.unwrap(),
    );
    check(
        "L601",
        &post.related(HtPost::tags).count().on(&tx).await.unwrap(),
    );
    check("L602", &tags_of(&post, &tx).await.ser());
}

// ---- habtm over students and lessons --------------------------------------------------------------

#[tokio::test]
async fn habtm_destroy_order__test_should_not_raise_error_if_have_foreign_key_in_the_join_table() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let student = HbStudent::new()
        .set(HbStudent::name, "Ben Bitdiddle")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let lesson = HbLesson::new()
        .set(HbLesson::name, "SICP")
        .create()
        .on(&tx)
        .await
        .unwrap();
    lesson
        .assoc(HbLesson::students)
        .push(&student)
        .on(&tx)
        .await
        .unwrap();
    student.clone().destroy().on(&tx).await.unwrap();
    // reloaded: the student is gone and so is its join row
    let students = HbStudent::query()
        .filter(HbStudent::id.eq(student.id))
        .count()
        .on(&tx)
        .await
        .unwrap();
    must("the student row is gone", students == 0);
    must(
        "its join row is gone",
        lesson
            .related(HbLesson::students)
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 0,
    );
    check("L26", &student);
}

#[tokio::test]
async fn associations__eager__test_deep_including_through_habtm() {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let posts = DeepPost::query()
        .includes(DeepPost::categories.includes(DeepCategory::categorizations))
        .order(DeepPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut first = posts[0].categories().to_vec();
    first.sort_by_key(|c| c.id);
    let mut second = posts[1].categories().to_vec();
    second.sort_by_key(|c| c.id);
    let n = no_queries("L1377", || first[0].categorizations().len()).await;
    check("L1377/0:assert_equal", &n);
    let n = no_queries("L1378", || first[1].categorizations().len()).await;
    check("L1378/0:assert_equal", &n);
    let n = no_queries("L1379", || second[0].categorizations().len()).await;
    check("L1379/0:assert_equal", &n);
}

// ---- belongs_to_associations_test.rb: the RecordInvalid half of `create_account!` -----------------
//
// `client.account` read back as the unsaved account is the owner's pending `has_one` target
// (a `Graph` draft, D519).

#[tokio::test]
async fn associations__belongs_to_associations__test_failing_create() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let client = a2::Firm::new()
        .set(a2::Firm::name, "Jimmy")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = client
        .assoc(a2::Firm::account)
        .create(a2::Account::new())
        .on(&tx)
        .await;
    check_err("L484", &account);
    // `client.account`: a record is a value and the failed `create` leaves nothing on it. The graph is what holds a new
    // account; its save fails for the same account, and it still holds it.
    let graph = Graph::of(&client).has_one(a2::Firm::account, a2::Account::new());
    let saved = graph.save_ref().on(&tx).await;
    if !matches!(saved, Err(Error::Validation { .. })) {
        panic!("the save of the client with an invalid account ended with {saved:?}");
    }
    let targets = graph.targets(a2::Firm::account);
    let draft = targets.first().expect("the draft is attached");
    check("L486", &draft.new_record());
    check_held("L485", &["refute_nil"], targets.len() == 1);
}

// ---- has_many_associations_test.rb: a raising destroy rolls both back ---------------------------

#[tokio::test]
async fn associations__has_many_associations__test_transaction_when_deleting_persisted() {
    // On the pool, where a write opens its own transaction.
    let cx = Cx::isolated(&["companies"]).await;
    let db = cx.db();
    let firm = RFirm::find(1).on(db).await.unwrap();
    let good = RClient::new()
        .set(RClient::name, "Good")
        .set(RClient::type_, "Client")
        .create()
        .on(db)
        .await
        .unwrap();
    let bad = RClient::new()
        .set(RClient::name, "Bad")
        .set(RClient::type_, "Client")
        .create()
        .on(db)
        .await
        .unwrap();
    firm.assoc(RFirm::clients_of_firm)
        .replace(&[good.clone(), bad.clone()])
        .on(db)
        .await
        .unwrap();
    // `Client.new(name: "Bad", raise_on_destroy: true)`: this client's destroy raises.
    RAISING_RCLIENT.store(*bad.id.get(), Ordering::SeqCst);
    // `destroy(good, bad)` opens its own transaction: the good client is back when the bad one raises.
    let destroyed: Result<Vec<RClient>> = firm
        .assoc(RFirm::clients_of_firm)
        .destroy_many(&[good, bad])
        .on(db)
        .await;
    RAISING_RCLIENT.store(0, Ordering::SeqCst);
    let failure = destroyed.unwrap_err();
    if !matches!(
        failure,
        Error::Aborted {
            operation: Op::Delete,
            ..
        } | Error::NotDestroyed { .. }
    ) {
        panic!("the destroy of the raising client ended with {failure:?}, not an aborted delete");
    }
    let clients = firm
        .related(RFirm::clients_of_firm)
        .all()
        .on(db)
        .await
        .unwrap();
    check("L1589", &rel("Client", &clients));
}

// ---- join_model_test.rb: `size` reads the counter cache -----------------------------------------

#[tokio::test]
async fn associations__join_model__test_has_many_through_collection_size_uses_counter_cache_if_it_exists(
) {
    let cx = Cx::new(&["categories", "categorizations"]).await;
    let tx = cx.tx().await;
    let mut general = CountedCategory::find(cat::GENERAL).on(&tx).await.unwrap();
    general.categorizations_count = Some(100);
    let proxy = general.assoc(CountedCategory::categorizations);
    // The count is the column's: no statement is sent.
    let (size, sql) = capture(proxy.size().on(&tx)).await;
    check("L545", &size.unwrap());
    if !sql.statements.is_empty() {
        panic!("`size` sent {:?}", sql.statements);
    }
    // `assert_not_predicate c.categorizations, :loaded?`: `size` read no rows
    check("L546", &!proxy.collection().loaded());
}

#[tokio::test]
async fn reflection__test_counter_cache_column_defaults_when_counter_cache_is_true() {
    let _cx = Cx::new(&[]).await;
    check(
        "L736",
        &info(CounterTrueAuthor::books)
            .counter_cache
            .map(RelColumn::name),
    );
}

#[tokio::test]
async fn associations__extension__test_extension_with_dirty_target() {
    use loco_orm_conformance::ar::assoc::hb::CommentsCollectionExtension;
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(capture(async {
        let welcome = ExtPost::find(post_fx::WELCOME).on(&tx).await?;
        let mut comments = welcome.assoc(ExtPost::comments).collection();
        comments.build(Comment::new().set(Comment::body, "New comment"));
        let hit = comments
            .with_content("New comment", &tx)
            .await?
            .is_some_and(|m| match m {
                loco_orm::write::TargetMember::Built(b) => {
                    b.get(Comment::body).as_deref() == Some("New comment")
                        && b.get(Comment::post_id) == Some(loco_orm::Id::new(post_fx::WELCOME))
                }
                _ => false,
            });
        Ok::<_, loco_orm::Error>(hit)
    }))
    .await;
    check("L43/0:assert", &found.unwrap());
    check_sql("L43", &sql);
}

#[tokio::test]
async fn associations__extension__test_proxy_association_after_scoped() {
    use loco_orm_conformance::ar::assoc::hb::CommentsAssociation;
    let cx = Cx::new(EXTENSION_FIXTURES).await;
    let tx = cx.tx().await;
    let (welcome, sql) = capture(ExtPost::find(post_fx::WELCOME).on(&tx)).await;
    let welcome = welcome.unwrap();
    check_sql("L79", &sql);
    let proxy = welcome.assoc(ExtPost::comments);
    check("L79/0:assert", &(proxy.the_association() == proxy));
    let scoped = welcome
        .assoc(ExtPost::comments)
        .scoped(|q| q.filter(Comment::id.gt(Id::new(0))));
    check("L80/0:assert", &(scoped.the_association() == proxy));
}
