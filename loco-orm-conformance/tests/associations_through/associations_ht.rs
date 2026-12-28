//! `associations/has_many_through_associations_test.rb`: the rows of unit HT (D202).
use crate::common::relation;
use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::k1 as k;
use loco_orm_conformance::ar::assoc::nq::{NqClub, NqMember, NqMembership};
use loco_orm_conformance::ar::assoc::sx::SxSpecialDeveloper;
use loco_orm_conformance::ar::assoc::t1::hmt::{
    Person as HmtPerson, Post as HmtPost, Reader as HmtReader,
};
use loco_orm_conformance::ar::assoc::{t3, t4};
use loco_orm_conformance::ar::cr::{CrCpkTag, CrOrder, CrOrderTag, ShBlogPost, ShTag};
use loco_orm_conformance::ar::ht::*;
use loco_orm_conformance::ar::js::{JsAuthor, JsFamily, JsFamilyTree, JsPost, JsUser};
use loco_orm_conformance::oracle::{check_pair_equal, known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays,
/// :categories_posts, :clubs, :memberships, :organizations, :author_favorites, ..`
const FIXTURES: &[&str] = &[
    "posts",
    "readers",
    "people",
    "comments",
    "authors",
    "categories",
    "taggings",
    "tags",
    "owners",
    "pets",
    "toys",
    "jobs",
    "references",
    "companies",
    "members",
    "author_addresses",
    "subscribers",
    "books",
    "subscriptions",
    "developers",
    "categorizations",
    "essays",
    "categories_posts",
    "clubs",
    "memberships",
    "organizations",
    "author_favorites",
];

// ---- the counters of a post's tags (`has_many :taggings, as: :taggable, counter_cache: :tags_count`) --

/// `post.reload.<column>`, NULL kept as NULL.
async fn counter(post: &HtPost, column: &str, tx: &Transaction<'_>) -> Option<i64> {
    let post = HtPost::find(post.id).on(tx).await.unwrap();
    match column {
        "tags_count" => post.tags_count,
        "tags_with_destroy_count" => post.tags_with_destroy_count,
        "tags_with_nullify_count" => post.tags_with_nullify_count,
        _ => post.indestructible_tags_count,
    }
    .map(i64::from)
}

/// `assert_difference`: after minus before, NULL when either is.
fn difference(after: Option<i64>, before: Option<i64>) -> Option<i64> {
    after.zip(before).map(|(after, before)| after - before)
}

/// A check Rails makes only by what follows from it (the join rows after an unlink): it stops the
/// port when it does not hold.
fn must(what: &str, holds: bool) {
    if !holds {
        panic!("{what}");
    }
}

/// How many taggings point at `tag`.
async fn taggings_of(tag: &HtTag, tx: &Transaction<'_>) -> u64 {
    HtTagging::query()
        .filter(HtTagging::tag_id.eq(tag.id))
        .count()
        .on(tx)
        .await
        .unwrap()
        .unsigned_abs()
}

/// `posts(:welcome)` and a tag it has created.
async fn doomed(tx: &Transaction<'_>) -> (HtPost, HtTag) {
    let post = HtPost::find(1).on(tx).await.unwrap();
    let tag = post
        .assoc(HtPost::tags)
        .create(HtTag::new().set(HtTag::name, "doomed"))
        .on(tx)
        .await
        .unwrap();
    (post, tag)
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_destroy(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let tags = i32::try_from(post.related(HtPost::tags).count().on(&tx).await.unwrap()).unwrap();
    post.clone()
        .change()
        .set(HtPost::tags_with_destroy_count, tags)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = counter(&post, "tags_with_destroy_count", &tx).await;
    HtPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .assoc(HtPost::tags_with_destroy)
        .delete(&tag)
        .on(&tx)
        .await
        .unwrap();
    let after = counter(&post, "tags_with_destroy_count", &tx).await;
    must(
        "the join row is destroyed",
        taggings_of(&tag, &tx).await == 0,
    );
    check("L622", &difference(after, before));
    check("L622/1:assert_equal", &after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_nullify(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let tags = i32::try_from(post.related(HtPost::tags).count().on(&tx).await.unwrap()).unwrap();
    post.clone()
        .change()
        .set(HtPost::tags_with_nullify_count, tags)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let tags_before = counter(&post, "tags_count", &tx).await;
    HtPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .assoc(HtPost::tags_with_nullify)
        .delete(&tag)
        .on(&tx)
        .await
        .unwrap();
    // the join row is nullified, not deleted: it no longer points at the tag, and the tag stays
    must(
        "the join row is detached from the tag",
        taggings_of(&tag, &tx).await == 0,
    );
    must(
        "the tag stays",
        HtTag::find(tag.id).on(&tx).await.unwrap().name.as_deref() == Some("doomed"),
    );
    let nullify_after = counter(&post, "tags_with_nullify_count", &tx).await;
    let tags_after = counter(&post, "tags_count", &tx).await;
    check("L632", &difference(tags_after, tags_before));
    check("L632/1:assert_equal", &nullify_after);
    check("L632/4:assert_equal", &tags_after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_replace_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let thinking = HtPost::find(2).on(&tx).await.unwrap();
    tag.assoc(HtTag::tagged_posts)
        .push(&thinking)
        .on(&tx)
        .await
        .unwrap();
    tag.assoc(HtTag::tagged_posts)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    must("the join rows are gone", taggings_of(&tag, &tx).await == 0);
    let taggings = post
        .related(HtPost::taggings)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let tags_count = counter(&post, "tags_count", &tx).await;
    check("L647#0", &tags_count);
    check_pair_equal("L647#0", &Some(taggings), &tags_count);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let before = counter(&post, "tags_count", &tx).await;
    tag.assoc(HtTag::tagged_posts)
        .destroy(&post)
        .on(&tx)
        .await
        .unwrap();
    let after = counter(&post, "tags_count", &tx).await;
    must(
        "the join row is destroyed",
        taggings_of(&tag, &tx).await == 0,
    );
    check("L654", &difference(after, before));
    check("L654/1:assert_equal", &after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy_with_indestructible_through_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(1).on(&tx).await.unwrap();
    let tag = post
        .assoc(HtPost::indestructible_tags)
        .create(HtTag::new().set(HtTag::name, "doomed"))
        .on(&tx)
        .await
        .unwrap();
    let tags = i32::try_from(
        post.related(HtPost::indestructible_tags)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    )
    .unwrap();
    post.clone()
        .change()
        .set(HtPost::indestructible_tags_count, tags)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = counter(&post, "indestructible_tags_count", &tx).await;
    // `before_destroy { throw :abort }`: the through record stays and so does the count.
    match HtPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .assoc(HtPost::indestructible_tags)
        .destroy(&tag)
        .on(&tx)
        .await
    {
        Err(Error::Aborted { .. } | Error::NotDestroyed { .. }) => {}
        other => panic!("the through record is destroyed: {other:?}"),
    }
    let after = counter(&post, "indestructible_tags_count", &tx).await;
    must(
        "the aborted destroy leaves the join row",
        HtIndestructibleTagging::query()
            .filter(HtIndestructibleTagging::tag_id.eq(tag.id))
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 1,
    );
    check("L664", &difference(after, before));
    check("L664/1:assert_equal", &after);
}

// ---- `primary_key:` on the source and on the owner ------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_primary_key_option(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HtAuthor::find(1).on(&tx).await.unwrap();
    let general = HtCategory::query()
        .filter(HtCategory::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let categories = david
        .related(HtAuthor::essay_categories_2)
        .order(HtCategory::id)
        .all()
        .on(&tx)
        .await;
    check("L1166", &relation("Category", &categories));
    let joined = HtAuthor::query()
        .joins(HtAuthor::essay_categories_2)
        .filter(HtCategory::id.eq(general.id))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1169", &joined);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_primary_key_option_on_source() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let post = HtPost::find(1).on(&tx).await.unwrap();
    // `categories(:general)`
    let category = HtCategory::find(1).on(&tx).await.unwrap();
    HtCategorization::new()
        .set(HtCategorization::post_id, 1)
        .set(HtCategorization::named_category_name, category.name.clone())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let categories = post
        .assoc(HtPost::named_categories)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // The keys of the loaded target are read from memory.
    let names: Vec<_> = categories.iter().map(|row| row.name.clone()).collect();
    check("L1256", &relation("Category", &Ok(categories.into_vec())));
    check("L1257", &names);
    let post = post.reload().on(&tx).await.unwrap();
    let names = post
        .related(HtPost::named_categories)
        .select(HtCategory::name)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1258", &names);
}

// ---- scopes on a through chain ----------------------------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_default_scope()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::new()
        .set(HtPost::title, "Beaches")
        .set(HtPost::body, "I like beaches!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    HtReader::new()
        .set(HtReader::person_id, Id::new(1))
        .set(HtReader::post_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    HtLazyReader::new()
        .set(HtLazyReader::person_id, Id::new(2))
        .set(HtLazyReader::post_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let people = post.related(HtPost::people).all().on(&tx).await.unwrap();
    check("L1425", &people.len());
    let lazy_people = post
        .related(HtPost::lazy_people)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1426", &lazy_people.len());
    let readers = post
        .related(HtPost::lazy_readers_unscope_skimmers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1428", &readers.len());
    let unscoped_people = post
        .related(HtPost::lazy_people_unscope_skimmers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1429", &unscoped_people.len());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_respects_join_model_default_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = HtAuthor::find(1).on(&tx).await.unwrap();
    let now = tx.now().naive_utc();
    let active = HtPostWd::new()
        .set(HtPostWd::author_id, author.id)
        .set(HtPostWd::title, "test post")
        .set(HtPostWd::body, "this is an active post")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let deleted = HtPostWd::new()
        .set(HtPostWd::author_id, author.id)
        .set(HtPostWd::title, "test post 2")
        .set(HtPostWd::body, "this is a deleted post")
        .set(HtPostWd::deleted_at, now)
        .create()
        .on(&tx)
        .await
        .unwrap();
    HtCommentWd::new()
        .set(HtCommentWd::body, "hi!")
        .set(HtCommentWd::post_id, active.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    HtCommentWd::new()
        .set(HtCommentWd::body, "hi!")
        .set(HtCommentWd::post_id, active.id)
        .set(HtCommentWd::deleted_at, now)
        .create()
        .on(&tx)
        .await
        .unwrap();
    HtCommentWd::new()
        .set(HtCommentWd::body, "hi!")
        .set(HtCommentWd::post_id, deleted.id)
        .set(HtCommentWd::deleted_at, now)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let count = author
        .related(HtAuthor::comments_on_posts_with_where_default_scope)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L1451", &count);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_unscope_should_affect_to_through_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = HtAuthor::find(2).on(&tx).await.unwrap();
    let comments = mary
        .related(HtAuthor::unordered_comments)
        .order(t3::Comment::id)
        .all()
        .on(&tx)
        .await;
    check("L1514", &relation("Comment", &comments));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_left_joined_same_table_with_through_table(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = HtAuthor::find(2).on(&tx).await.unwrap();
    let rows = mary
        .related(HtAuthor::comments)
        .left_joins(t3::Comment::post)
        .order(t3::Comment::id)
        .all()
        .on(&tx)
        .await;
    check("L1510", &relation("Comment", &rows));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorphic_source(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = HtTag::find(1).on(&tx).await.unwrap();
    let post = general
        .assoc(HtTag::tagged_posts)
        .create(
            HtPost::new()
                .set(HtPost::title, "foo")
                .set(HtPost::body, "bar"),
        )
        .on(&tx)
        .await
        .unwrap();
    let reloaded = HtPost::find(post.id).on(&tx).await.unwrap();
    let tags = reloaded
        .related(HtPost::tags)
        .order(HtTag::id)
        .all()
        .on(&tx)
        .await;
    check("L1328", &relation("Tag", &tags));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorhic_join_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let zine = HtZine::new().create().on(&tx).await.unwrap();
    // `assert_nothing_raised { zine.polymorphic_humans.build.save! }`: it is the `unwrap`.
    zine.assoc(HtZine::polymorphic_humans)
        .create(HtHuman::new())
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1336",
        &zine
            .related(HtZine::polymorphic_humans)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1337",
        &zine
            .related(HtZine::interests)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_explicitly_joining_join_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let blackbeard = HtOwner::find(1).on(&tx).await.unwrap();
    // `owner.toys.with_pet`: the order is the pets' (`pets.name desc`), then the toy's key.
    let joined = blackbeard
        .related(HtOwner::toys)
        .joins(HtToy::pet)
        .order(HtToy::toy_id)
        .all()
        .on(&tx)
        .await;
    check("L1323", &relation("Toy", &joined));
}

// ---- the other scopes and writers -----------------------------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_do_not_cache_association_reader_if_the_though_method_has_default_scopes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = HtMember::new().create().on(&tx).await.unwrap();
    let club = HtClub::new().create().on(&tx).await.unwrap();
    HtTenantMembership::new()
        .set(HtTenantMembership::member_id, member.id)
        .set(HtTenantMembership::club_id, club.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    set_current_member(Some(*member.id.get()));
    let clubs = member
        .related(HtMember::tenant_clubs)
        .order(HtClub::id)
        .all()
        .on(&tx)
        .await;
    check("L1488", &relation("Club", &clubs));
    set_current_member(None);
    let other_member = HtMember::new().create().on(&tx).await.unwrap();
    let other_club = HtClub::new().create().on(&tx).await.unwrap();
    HtTenantMembership::new()
        .set(HtTenantMembership::member_id, other_member.id)
        .set(HtTenantMembership::club_id, other_club.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let clubs = other_member
        .related(HtMember::tenant_clubs)
        .order(HtClub::id)
        .all()
        .on(&tx)
        .await;
    check("L1500", &relation("Club", &clubs));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_update_ids_with_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = HtAuthor::new()
        .set(HtAuthor::name, "Bill")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let category = HtCategory::find(1).on(&tx).await.unwrap();
    author
        .assoc(HtAuthor::special_categories_with_condition)
        .set_ids([category.id])
        .on(&tx)
        .await
        .unwrap();
    author
        .assoc(HtAuthor::nonspecial_categories_with_condition)
        .set_ids([category.id])
        .on(&tx)
        .await
        .unwrap();
    let special = author
        .assoc(HtAuthor::special_categories_with_condition)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check("L1568", &special);
    let nonspecial = author
        .assoc(HtAuthor::nonspecial_categories_with_condition)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check("L1569", &nonspecial);
    author
        .assoc(HtAuthor::nonspecial_categories_with_condition)
        .set_ids::<Id<HtCategory>>([])
        .on(&tx)
        .await
        .unwrap();
    let author = HtAuthor::find(*author.id.get()).on(&tx).await.unwrap();
    let special = author
        .assoc(HtAuthor::special_categories_with_condition)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check("L1574", &special);
    let nonspecial = author
        .assoc(HtAuthor::nonspecial_categories_with_condition)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check("L1575", &nonspecial);
}

/// `posts(:welcome).author_address_extra_with_address`: a through over two `belongs_to`; the
/// `includes` in the first link's scope loads nothing the relation reads.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_includes_in_through_association_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = HtPost::find(1).on(&tx).await.unwrap();
    let (rows, sql) = capture(
        welcome
            .related(HtPost::author_address_extra_with_address)
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L1393", &sql);
    check("L1393/1:refute", &rows.unwrap().is_empty());
}

// ---- a through built from a relation with conditions, and a sum over a doubled join ---------------------

/// `books(:awdr).subscribers.where(nick: "marklazz").build`: the block's value is an unsaved
/// `Subscriber` (`id` nil, `books_count` and `update_count` 0); `relation.build` answers a `Built`,
/// which reads each attribute as the record would (`Built::read`, D459).
#[tokio::test]
async fn associations__has_many_through_associations__test_build_a_model_from_hm_through_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1).on(&tx).await.unwrap();
    let built = awdr
        .related(t4::Book::subscribers)
        .filter(t4::Subscriber::nick.eq("marklazz"))
        .build(t4::Subscriber::new());
    check(
        "L1074",
        &serde_json::json!({
            "__record": "Subscriber",
            "attributes": {
                "nick": built.read(t4::Subscriber::nick),
                "name": built.read(t4::Subscriber::name),
                "id": built.read(t4::Subscriber::legacy_id),
                "books_count": built.read(t4::Subscriber::books_count),
                "update_count": built.read(t4::Subscriber::update_count),
            },
        }),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1).on(&tx).await.unwrap();
    let built = awdr
        .related(t4::Book::subscribers)
        .filter(t4::Subscriber::nick.eq("marklazz"))
        .build(t4::Subscriber::new());
    check("L1079", &built.read(t4::Subscriber::nick));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_multiple_where_clauses(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1).on(&tx).await.unwrap();
    let built = awdr
        .related(t4::Book::subscribers)
        .filter(t4::Subscriber::nick.eq("marklazz"))
        .filter(t4::Subscriber::name.eq("Marcelo Giorgi"))
        .build(t4::Subscriber::new());
    check("L1084", &built.read(t4::Subscriber::nick));
    check("L1085", &built.read(t4::Subscriber::name));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_associations_sum_on_columns(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post1 = HmtPost::new()
        .set(HmtPost::title, "active")
        .set(HmtPost::body, "sample")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post2 = HmtPost::new()
        .set(HmtPost::title, "inactive")
        .set(HmtPost::body, "sample")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut people = Vec::new();
    for (name, followers) in [("aaron", 1), ("schmit", 2), ("bill", 3), ("cal", 4)] {
        people.push(
            HmtPerson::new()
                .set(HmtPerson::first_name, name)
                .set(HmtPerson::followers_count, followers)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    for post in [&post1, &post2] {
        for person in &people {
            HmtReader::new()
                .set(HmtReader::post_id, post.id)
                .set(HmtReader::person_id, person.id)
                .create()
                .on(&tx)
                .await
                .unwrap();
        }
    }
    let active = || {
        HmtPerson::query()
            .joins(HmtPerson::readers)
            .joins(HmtPerson::posts)
            .distinct()
            .filter(HmtPost::title.eq("active"))
    };
    let loaded = active().order(HmtPerson::id).all().on(&tx).await.unwrap();
    check(
        "L1367",
        &loaded
            .iter()
            .map(|p| p.followers_count.map(i64::from))
            .sum::<Option<i64>>(),
    );
    check(
        "L1368",
        &active()
            .sum(HmtPerson::followers_count)
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1369",
        &active()
            .sum(HmtPerson::followers_count)
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_deleting_from_has_many_through_a_belongs_to_should_not_try_to_update_counter(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let post = HtPost::find(1).on(&tx).await.unwrap();
    let address = HtAuthorAddress::find(1).on(&tx).await.unwrap();
    let (addresses, sql) = capture(post.related(HtPost::author_addresses).all().on(&tx)).await;
    check_relation_sql("L1246", &sql);
    let ids: Vec<_> = addresses.unwrap().iter().map(|row| row.id).collect();
    check("L1246/2:assert", &ids.contains(&address.id));
    let (deleted, sql) = capture(
        post.assoc(HtPost::author_addresses)
            .delete(&address)
            .on(&tx),
    )
    .await;
    must("the join row is deleted", deleted.unwrap() == 1);
    // A counter would be moved by an `UPDATE`: there is none, as the post has no `author_count`.
    let update = sql.statements.iter().find(|s| s.starts_with("UPDATE"));
    check("L1248", &update);
}

/// `Person.create! first_name: "Sarah", primary_contact_id: susan.id, ..`: `agents_of_agents` is
/// `agents` through `agents`, `people` read twice. The `setup`'s dummy person takes id 4.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_has_many_association_to_self(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    HmtPerson::new()
        .set(HmtPerson::first_name, "gummy")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let susan = HmtPerson::find(3).on(&tx).await.unwrap();
    let sarah = HmtPerson::new()
        .set(HmtPerson::first_name, "Sarah")
        .set(HmtPerson::primary_contact_id, *susan.id.get())
        .set(HmtPerson::gender, "F")
        .set(HmtPerson::number1_fan_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    HmtPerson::new()
        .set(HmtPerson::first_name, "John")
        .set(HmtPerson::primary_contact_id, *sarah.id.get())
        .set(HmtPerson::gender, "M")
        .set(HmtPerson::number1_fan_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let agents = sarah
        .related(HmtPerson::agents)
        .order(HmtPerson::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L985", &agents);
    // `susan.agents.flat_map(&:agents).sort` is `susan.agents_of_agents.sort` (by id).
    let direct = susan
        .related(HmtPerson::agents_of_agents)
        .order(HmtPerson::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L986", &direct);
}

// ---- recorded gaps (research/orm-eval/state/GAPS-PP.md) ---------------------------------------------------

/// the only recorded assertion is `assert_no_queries` around loaded accessors (D178).
#[tokio::test]
async fn associations__has_many_through_associations__test_preload_multiple_instances_of_the_same_record(
) {
    // Rails L120: two memberships of one club, `Club.joins(:memberships).preload(:membership)`,
    // then `preloaded_clubs.each(&:membership)` under `assert_no_queries`.
    let cx = Cx::new(&["clubs", "members", "memberships"]).await;
    let tx = cx.tx().await;
    let club = NqClub::new()
        .set(NqClub::name, "Aaron cool banana club")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for name in ["Aaron", "Bob"] {
        let member = NqMember::new()
            .set(NqMember::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
        NqMembership::new()
            .set(NqMembership::club_id, club.id)
            .set(NqMembership::member_id, member.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let clubs = NqClub::query()
        .joins(NqClub::memberships)
        .includes(NqClub::membership)
        .order(NqClub::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        clubs
            .iter()
            .map(|c| c.membership().cloned())
            .collect::<Vec<_>>()
    })
    .await;
    check("L126/1:assert_equal", &sql.statements.len());
}

/// `authors(:mary).comments.merge(Post.joins(:comments))`: `merge_joined` takes a query of a table the receiving query's scope holds, and `related` of a through is a query of the target alone (the through table is not in its scope).
#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `authors(:mary).comments.merge(Post.joins(:comments))`
    let mary = HtAuthor::find(2).on(&tx).await.unwrap();
    let comments = mary
        .related_through(HtAuthor::comments)
        .merge_joined(t3::Post::query().joins(t3::Post::comments))
        .all()
        .on(&tx)
        .await;
    check("L74", &relation("Comment", &comments));
}

/// as `test_through_association_with_joins`, with `left_joins`.
#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_left_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `authors(:mary).comments.merge(Post.left_joins(:comments))`
    let mary = HtAuthor::find(2).on(&tx).await.unwrap();
    let comments = mary
        .related_through(HtAuthor::comments)
        .merge_joined(t3::Post::query().left_joins(t3::Post::comments))
        .all()
        .on(&tx)
        .await;
    check("L78", &relation("Comment", &comments));
}

/// `SpecialContract`: `belongs_to :special_developer, foreign_key: "developer_id"`.
#[model(table_name = "contracts")]
#[belongs_to(special_developer: SxSpecialDeveloper, foreign_key = developer_id)]
pub struct HtSpecialContract {
    pub id: Id<HtSpecialContract>,
    pub developer_id: Option<Id<SxSpecialDeveloper>>,
    pub company_id: Option<Id<HtSpecialCompany>>,
}

/// `Company`: `has_many :special_contracts, -> { includes(:special_developer).where.not("developers.id": nil) }` and
/// `has_many :special_developers, through: :special_contracts`.
#[model(table_name = "companies")]
#[has_many(special_contracts: HtSpecialContract, foreign_key = company_id,
    scope = |q| q.joins(HtSpecialContract::special_developer).filter(SxSpecialDeveloper::id.is_not_null()))]
#[has_many(special_developers: SxSpecialDeveloper, through = special_contracts, source = special_developer)]
pub struct HtSpecialCompany {
    pub id: Id<HtSpecialCompany>,
    pub name: Option<String>,
}

/// `company.special_developers.where.not("contracts.id": nil)`: the condition on the join table is `filter_link`.
#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_through_scope_and_nested_where(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let company = HtSpecialCompany::new()
        .set(HtSpecialCompany::name, "special")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developer = SxSpecialDeveloper::new().create().on(&tx).await.unwrap();
    HtSpecialContract::new()
        .set(HtSpecialContract::company_id, company.id)
        .set(HtSpecialContract::developer_id, developer.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Contracts without a developer are not the company's special contracts: the scope of the
    // through association keeps this one out.
    HtSpecialContract::new()
        .set(HtSpecialContract::company_id, company.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let contracts = company
        .related(HtSpecialCompany::special_contracts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    must("the scope of special_contracts applies", contracts == 1);
    let rows = company
        .related(HtSpecialCompany::special_developers)
        .filter_link(HtSpecialContract::id.is_not_null())
        .all()
        .on(&tx)
        .await;
    check("L86", &relation("SpecialDeveloper", &rows));
}

/// `Cpk::Tag has_many :orders, through: :order_tags` over composite keys.
#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all_on_composite_primary_key_model(
) {
    use loco_orm_conformance::ar::assoc::ck::CkCpkTag;
    let cx = Cx::new(&["cpk_orders", "cpk_tags", "cpk_order_tags"]).await;
    let tx = cx.tx().await;
    // `cpk_tag_loyal_customer`
    let tag = CkCpkTag::find(Id::new(922_593_408)).on(&tx).await.unwrap();
    let before = tag
        .related(CkCpkTag::orders)
        .order(CrOrder::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_unordered("L456", &before);
    check("L456/1:refute", &before.is_empty());
    // `tag.orders.destroy_all`: the join rows of the tag are read and destroyed one by one.
    let (removed, sql) = capture(tag.assoc(CkCpkTag::orders).destroy_all().on(&tx)).await;
    removed.unwrap();
    let deletes = sql
        .statements
        .iter()
        .filter(|s| s.starts_with("DELETE"))
        .count();
    must("one DELETE for each join row", deletes == before.len());
    let after = tag.related(CkCpkTag::orders).all().on(&tx).await;
    check("L459", &relation("Cpk::Order", &after));
    let again = tag.related(CkCpkTag::orders).all().on(&tx).await;
    check("L460", &relation("Cpk::Order", &again));
}

/// `Cpk::Order` / `Cpk::OrderTag` relations over a composite key.
#[tokio::test]
async fn associations__has_many_through_associations__test_composite_primary_key_join_table() {
    let cx = Cx::new(&["cpk_orders", "cpk_tags", "cpk_order_tags"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::status, "open")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let tag = CrCpkTag::query()
        .filter(CrCpkTag::name.eq("Loyal customer"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let order_tag = CrOrderTag::new()
        .set(CrOrderTag::order_id, i32::try_from(order.id).unwrap())
        .set(CrOrderTag::tag_id, tag.id)
        .set(CrOrderTag::attached_by, "Nikita")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found_order = order_tag
        .related(CrOrderTag::order)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L469", &found_order);
    let found_tag = order_tag
        .related(CrOrderTag::tag)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L470", &found_tag);
    order_tag
        .change()
        .set(CrOrderTag::attached_reason, "This is our loyal customer")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let order_tags = order
        .related(CrOrder::order_tags)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let reason = order_tags
        .iter()
        .find(|link| link.tag_id == tag.id)
        .and_then(|link| link.attached_reason.clone());
    check("L475", &reason);
}

/// `Reference.before_destroy` writes `person.update comments:` on the executor the delete runs on (`before_destroy_in`).
async fn job_count(tx: &Transaction<'_>) -> i64 {
    t4::Job::query().count().on(tx).await.unwrap()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_destroy(
) {
    use std::sync::atomic::Ordering;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    t4::MAKE_COMMENTS.store(true, Ordering::SeqCst);
    let person = t4::Person::find(1).on(&tx).await.unwrap();
    let job = t4::Job::find(3).on(&tx).await.unwrap();
    let jobs_before = job_count(&tx).await;
    let own_before = person
        .related(t4::Person::jobs)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let refs_before = t4::Reference::query().count().on(&tx).await.unwrap();
    check("L554", &(own_before >= 2));
    let done = person
        .assoc(t4::Person::jobs_with_dependent_destroy)
        .delete(&job)
        .on(&tx)
        .await;
    t4::MAKE_COMMENTS.store(false, Ordering::SeqCst);
    done.unwrap();
    let jobs_after = job_count(&tx).await;
    let own_after = person
        .related(t4::Person::jobs)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let refs_after = t4::Reference::query().count().on(&tx).await.unwrap();
    must("no job is destroyed", jobs_after == jobs_before);
    must("the person has one job fewer", own_after == own_before - 1);
    must("the join row is destroyed", refs_after == refs_before - 1);
    check("L556/1:assert_equal", &own_after);
    check("L556/3:assert_equal", &refs_after);
    check("L556/6:assert_equal", &jobs_after);
    let reloaded = t4::Person::find(1).on(&tx).await.unwrap();
    check("L563", &reloaded.comments);
}

/// `Author` with `has_many :posts_with_no_comments, -> { includes(:comments).where("comments.id" => nil) }` and the
/// readers through it.
#[model(table_name = "authors")]
#[has_many(posts_with_no_comments: JsPost, foreign_key = author_id,
    scope = |q| q.includes(JsPost::comments).references(JsPost::comments).filter(condition("comments.id IS NULL")))]
#[has_many(lazy_readers_skimmers_or_not_2: t4::LazyReader,
    through = posts_with_no_comments, source = lazy_readers_skimmers_or_not)]
pub struct SkAuthor {
    pub id: Id<SkAuthor>,
    pub name: String,
}

/// The scope of the link includes the comments and names their table: read by `related`, `includes` and `eager_load`.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_includes(
) {
    // The include in the scope is read by a statement of its own, so the condition finds no comments table.
    if known_gap(OracleDialect::Sqlite, "scope-includes-reference")
        || known_gap(OracleDialect::Postgres, "scope-includes-reference")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = SkAuthor::query().last().on(&tx).await.unwrap().unwrap();
    let related = author
        .related(SkAuthor::lazy_readers_skimmers_or_not_2)
        .all()
        .on(&tx)
        .await;
    check("L1122", &relation("LazyReader", &related));
    let preloaded = SkAuthor::query()
        .includes(SkAuthor::lazy_readers_skimmers_or_not_2)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1123",
        &relation(
            "LazyReader",
            &Ok::<_, loco_orm::Error>(preloaded.lazy_readers_skimmers_or_not_2().to_vec()),
        ),
    );
    let eager = SkAuthor::query()
        .eager_load(SkAuthor::lazy_readers_skimmers_or_not_2)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1124",
        &relation(
            "LazyReader",
            &Ok::<_, loco_orm::Error>(eager.lazy_readers_skimmers_or_not_2().to_vec()),
        ),
    );
}

/// as `..through_scope_with_includes` (`posts_with_no_comments_2`).
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_joins(
) {
    // `posts_with_no_comments_2`'s scope joins the comments (`-> { left_joins(:comments).where("comments.id": nil) }`): read through a `through` by `related`, `includes` and `eager_load`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = JsAuthor::query().last().on(&tx).await.unwrap().unwrap();
    let related = author
        .related(JsAuthor::lazy_readers_skimmers_or_not_3)
        .all()
        .on(&tx)
        .await;
    check("L1129", &relation("LazyReader", &related));
    let preloaded = JsAuthor::query()
        .includes(JsAuthor::lazy_readers_skimmers_or_not_3)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1130",
        &relation(
            "LazyReader",
            &Ok::<_, loco_orm::Error>(preloaded.lazy_readers_skimmers_or_not_3().to_vec()),
        ),
    );
    let eager = JsAuthor::query()
        .eager_load(JsAuthor::lazy_readers_skimmers_or_not_3)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1131",
        &relation(
            "LazyReader",
            &Ok::<_, loco_orm::Error>(eager.lazy_readers_skimmers_or_not_3().to_vec()),
        ),
    );
}

/// `general_categorizations` (`joins(:category).where("categories.name": "General")`) is the through
/// link of `general_posts`: two `eager_load`s over the same links share one join of each table.
#[tokio::test]
async fn associations__has_many_through_associations__test_duplicated_has_many_through_with_through_scope_with_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(Id::new(1)).on(&tx).await.unwrap();
    let thinking = k::Post::find(Id::new(2)).on(&tx).await.unwrap();
    let technology = k::Category::find(Id::new(2)).on(&tx).await.unwrap();
    let created = k::Categorization::new()
        .set(k::Categorization::author_id, Some(david.id))
        .set(k::Categorization::post_id, Some(thinking.id))
        .set(k::Categorization::category_id, Some(technology.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let preloaded = k::Author::query()
        .includes(k::Author::general_posts)
        .includes(k::Author::general_categorizations)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1138",
        &relation(
            "Categorization",
            &Ok::<_, loco_orm::Error>(preloaded.general_categorizations().to_vec()),
        ),
    );
    let eager = k::Author::query()
        .eager_load(k::Author::general_posts)
        .eager_load(k::Author::general_categorizations)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1139",
        &relation(
            "Categorization",
            &Ok::<_, loco_orm::Error>(eager.general_categorizations().to_vec()),
        ),
    );
    let preloaded = k::Author::query()
        .includes(k::Author::general_categorizations)
        .includes(k::Author::general_posts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1142",
        &relation(
            "Post",
            &Ok::<_, loco_orm::Error>(preloaded.general_posts().to_vec()),
        ),
    );
    let eager = k::Author::query()
        .eager_load(k::Author::general_categorizations)
        .eager_load(k::Author::general_posts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1143",
        &relation(
            "Post",
            &Ok::<_, loco_orm::Error>(eager.general_posts().to_vec()),
        ),
    );
    if created.author_id != Some(david.id) {
        panic!("the created categorization lost its author");
    }
}

/// `for_first_author` joins `posts`, which the through chain already reads: the scope's join is read
/// under the alias `posts_comments` and its condition keeps naming `posts`, as Rails writes it.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_has_joined_same_table_with_parent_relation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = JsAuthor::query()
        .joins(JsAuthor::comments_for_first_author)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1506", &found);
}

/// `users[0].family_members`: `family_trees` is read twice and both reads carry `where(token: nil)`; the earlier read is aliased and keeps its scope.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_should_respect_table_alias(
) {
    // `has_many :family_members, through: :family` (a `has_one` through `family_tree`) reads
    // `family_trees` twice, and both reads carry `where(token: nil)`: the earlier read is aliased.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let family = JsFamily::new().create().on(&tx).await.unwrap();
    let mut users = Vec::new();
    for _ in 0..3 {
        users.push(JsUser::new().create().on(&tx).await.unwrap());
    }
    for (user, token) in [(0, None), (1, None), (2, Some("wat".to_owned()))] {
        let _tree = JsFamilyTree::new()
            .set(JsFamilyTree::member_id, Some(users[user].id))
            .set(JsFamilyTree::family_id, Some(family.id))
            .set(JsFamilyTree::token, token)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let first = users[0]
        .related(JsUser::family_members)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1528", &first.len());
    let third = users[2]
        .related(JsUser::family_members)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1529", &third.len());
}

/// `Sharded::BlogPost has_many :tags, through:` over `query_constraints`.
#[tokio::test]
async fn associations__has_many_through_associations__test_post_has_many_tags_through_association_with_composite_query_constraints(
) {
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    let blog_post = ShBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    let mut expected: Vec<i64> = blog_post
        .related(ShBlogPost::blog_post_tags)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .filter_map(|link| link.tag_id)
        .collect();
    expected.sort_unstable();
    let (tags, sql) = capture(blog_post.related(ShBlogPost::tags).all().on(&tx)).await;
    let tag_ids: Vec<i64> = tags.unwrap().iter().map(|tag| tag.id).collect();
    let first = sql.statements.first().unwrap();
    check_match(
        "L1679",
        first,
        r#"ON .*"sharded_tags"\."blog_id" = "sharded_blog_posts_tags"\."blog_id" .* WHERE"#,
    );
    check_match(
        "L1680",
        first,
        r#"WHERE .*"sharded_blog_posts_tags"\."blog_id" = "#,
    );
    check_unordered("L1682", &tag_ids);
    let mut sorted = tag_ids;
    sorted.sort_unstable();
    // `assert_equal expected_tag_ids.sort, tag_ids.sort`: the join rows name the same tags.
    check(
        "L1683",
        if sorted == expected {
            &expected
        } else {
            &sorted
        },
    );
}

/// `Sharded::Tag has_many :blog_posts, through:` over `query_constraints`.
#[tokio::test]
async fn associations__has_many_through_associations__test_tags_has_manu_posts_through_association_with_composite_query_constraints(
) {
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    let tag = ShTag::find((969_142_904, 903_601_338))
        .on(&tx)
        .await
        .unwrap();
    let (posts, sql) = capture(tag.related(ShTag::blog_posts).all().on(&tx)).await;
    let post_ids: Vec<i64> = posts.unwrap().iter().map(|post| post.id).collect();
    let first = sql.statements.first().unwrap();
    check_match(
        "L1696",
        first,
        r#"ON .*"sharded_blog_posts"\."blog_id" = "sharded_blog_posts_tags"\."blog_id" .* WHERE"#,
    );
    check_match(
        "L1697",
        first,
        r#"WHERE .*"sharded_blog_posts_tags"\."blog_id" = "#,
    );
    check_unordered("L1699", &post_ids);
    let mut sorted = post_ids;
    sorted.sort_unstable();
    check("L1700", &sorted);
}

/// `Club.has_many :special_favorites, through: :distinct_memberships` (`-> { distinct }`): the
/// head's scope only gives a `distinct`; a link before it does not.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_should_not_be_fully_merged(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = HtClub::new().create().on(&tx).await.unwrap();
    let (_, sql) = capture(club.related(HtClub::special_favorites).all().on(&tx)).await;
    let distinct = sql
        .statements
        .iter()
        .any(|s| s.to_uppercase().contains("DISTINCT"))
        .then_some(true);
    check("L1474", &distinct);
}
