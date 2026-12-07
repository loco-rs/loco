//! `associations/has_many_through_associations_test.rb`: the rows of unit HT (D202).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::t1::hmt::{Person as HmtPerson, Post as HmtPost, Reader as HmtReader};
use loco_orm_conformance::ar::assoc::{t3, t4};
use loco_orm_conformance::ar::assoc::k1 as k;
use loco_orm_conformance::ar::ht::*;
use loco_orm_conformance::ar::js::{JsAuthor, JsFamily, JsFamilyTree, JsUser};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays,
/// :categories_posts, :clubs, :memberships, :organizations, :author_favorites, ..`
const FIXTURES: &[&str] = &[
    "posts", "readers", "people", "comments", "authors", "categories", "taggings", "tags", "owners",
    "pets", "toys", "jobs", "references", "companies", "members", "author_addresses", "subscribers",
    "books", "subscriptions", "developers", "categorizations", "essays", "categories_posts",
    "clubs", "memberships", "organizations", "author_favorites",
];

// ---- the counters of a post's tags (`has_many :taggings, as: :taggable, counter_cache: :tags_count`) --

/// `post.reload.<column>`, NULL kept as NULL.
async fn counter(post: &HtPost, column: &str, tx: &Transaction<'_>) -> Option<i64> {
    let post = HtPost::find(post.id, tx).await.unwrap();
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
    HtTagging::query().filter(HtTagging::tag_id.eq(tag.id)).count(tx).await.unwrap().unsigned_abs()
}

/// `posts(:welcome)` and a tag it has created.
async fn doomed(tx: &Transaction<'_>) -> (HtPost, HtTag) {
    let post = HtPost::find(1, tx).await.unwrap();
    let tag = post.assoc(HtPost::tags).create(HtTag::new().name("doomed"), tx).await.unwrap();
    (post, tag)
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let tags = i32::try_from(post.related(HtPost::tags).count(&tx).await.unwrap()).unwrap();
    post.clone().change().tags_with_destroy_count(tags).update(&tx).await.unwrap();
    let before = counter(&post, "tags_with_destroy_count", &tx).await;
    HtPost::find(1, &tx).await.unwrap().assoc(HtPost::tags_with_destroy).delete(&tag, &tx).await.unwrap();
    let after = counter(&post, "tags_with_destroy_count", &tx).await;
    must("the join row is destroyed", taggings_of(&tag, &tx).await == 0);
    check("L622", &difference(after, before));
    check("L622/1:assert_equal", &after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_nullify() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let tags = i32::try_from(post.related(HtPost::tags).count(&tx).await.unwrap()).unwrap();
    post.clone().change().tags_with_nullify_count(tags).update(&tx).await.unwrap();
    let tags_before = counter(&post, "tags_count", &tx).await;
    HtPost::find(1, &tx).await.unwrap().assoc(HtPost::tags_with_nullify).delete(&tag, &tx).await.unwrap();
    // the join row is nullified, not deleted: it no longer points at the tag, and the tag stays
    must("the join row is detached from the tag", taggings_of(&tag, &tx).await == 0);
    must("the tag stays", HtTag::find(tag.id, &tx).await.unwrap().name.as_deref() == Some("doomed"));
    let nullify_after = counter(&post, "tags_with_nullify_count", &tx).await;
    let tags_after = counter(&post, "tags_count", &tx).await;
    check("L632", &difference(tags_after, tags_before));
    check("L632/1:assert_equal", &nullify_after);
    check("L632/4:assert_equal", &tags_after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_replace_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let thinking = HtPost::find(2, &tx).await.unwrap();
    tag.assoc(HtTag::tagged_posts).push(&thinking, &tx).await.unwrap();
    tag.assoc(HtTag::tagged_posts).replace(&[], &tx).await.unwrap();
    must("the join rows are gone", taggings_of(&tag, &tx).await == 0);
    // `assert_equal(post.taggings.count, post.tags_count)`
    check("L647", &post.related(HtPost::taggings).count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, tag) = doomed(&tx).await;
    let before = counter(&post, "tags_count", &tx).await;
    tag.assoc(HtTag::tagged_posts).destroy(&post, &tx).await.unwrap();
    let after = counter(&post, "tags_count", &tx).await;
    must("the join row is destroyed", taggings_of(&tag, &tx).await == 0);
    check("L654", &difference(after, before));
    check("L654/1:assert_equal", &after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy_with_indestructible_through_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(1, &tx).await.unwrap();
    let tag = post.assoc(HtPost::indestructible_tags).create(HtTag::new().name("doomed"), &tx).await.unwrap();
    let tags = i32::try_from(post.related(HtPost::indestructible_tags).count(&tx).await.unwrap()).unwrap();
    post.clone().change().indestructible_tags_count(tags).update(&tx).await.unwrap();
    let before = counter(&post, "indestructible_tags_count", &tx).await;
    // `before_destroy { throw :abort }`: the through record stays and so does the count.
    match HtPost::find(1, &tx).await.unwrap().assoc(HtPost::indestructible_tags).destroy(&tag, &tx).await {
        Err(Error::Aborted { .. }) => {}
        other => panic!("the through record is destroyed: {other:?}"),
    }
    let after = counter(&post, "indestructible_tags_count", &tx).await;
    must(
        "the aborted destroy leaves the join row",
        HtIndestructibleTagging::query().filter(HtIndestructibleTagging::tag_id.eq(tag.id)).count(&tx).await.unwrap() == 1,
    );
    check("L664", &difference(after, before));
    check("L664/1:assert_equal", &after);
}

// ---- `primary_key:` on the source and on the owner ------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_primary_key_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HtAuthor::find(1, &tx).await.unwrap();
    let general = HtCategory::query().filter(HtCategory::name.eq("General")).first(&tx).await.unwrap().unwrap();
    let categories = david.related(HtAuthor::essay_categories_2).order_by(HtCategory::id).all(&tx).await;
    check("L1166", &relation("Category", &categories));
    let joined = HtAuthor::query()
        .join(HtAuthor::essay_categories_2)
        .filter(HtCategory::id.eq(general.id))
        .first(&tx)
        .await
        .unwrap();
    check("L1169", &joined);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_primary_key_option_on_source() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(1, &tx).await.unwrap();
    HtCategorization::new().post_id(1).named_category_name("General").create(&tx).await.unwrap();
    let categories = post.related(HtPost::named_categories).order_by(HtCategory::id).all(&tx).await;
    check("L1256", &relation("Category", &categories));
    let names = post.related(HtPost::named_categories).order_by(HtCategory::id).select(HtCategory::name).all(&tx).await.unwrap();
    check("L1257", &names);
    let reloaded = HtPost::find(1, &tx).await.unwrap();
    let names = reloaded.related(HtPost::named_categories).order_by(HtCategory::id).select(HtCategory::name).all(&tx).await.unwrap();
    check("L1258", &names);
}

// ---- scopes on a through chain ----------------------------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::new().title("Beaches").body("I like beaches!").create(&tx).await.unwrap();
    HtReader::new().person_id(Id::new(1)).post_id(post.id).create(&tx).await.unwrap();
    HtLazyReader::new().person_id(Id::new(2)).post_id(post.id).create(&tx).await.unwrap();
    let people = post.related(HtPost::people).all(&tx).await.unwrap();
    check("L1425", &people.len());
    let lazy_people = post.related(HtPost::lazy_people).all(&tx).await.unwrap();
    check("L1426", &lazy_people.len());
    let readers = post.related(HtPost::lazy_readers_unscope_skimmers).all(&tx).await.unwrap();
    check("L1428", &readers.len());
    let unscoped_people = post.related(HtPost::lazy_people_unscope_skimmers).all(&tx).await.unwrap();
    check("L1429", &unscoped_people.len());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_respects_join_model_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = HtAuthor::find(1, &tx).await.unwrap();
    let now = tx.now().naive_utc();
    let active = HtPostWd::new().author_id(author.id).title("test post").body("this is an active post").create(&tx).await.unwrap();
    let deleted = HtPostWd::new()
        .author_id(author.id)
        .title("test post 2")
        .body("this is a deleted post")
        .deleted_at(now)
        .create(&tx)
        .await
        .unwrap();
    HtCommentWd::new().body("hi!").post_id(active.id).create(&tx).await.unwrap();
    HtCommentWd::new().body("hi!").post_id(active.id).deleted_at(now).create(&tx).await.unwrap();
    HtCommentWd::new().body("hi!").post_id(deleted.id).deleted_at(now).create(&tx).await.unwrap();
    let count = author.related(HtAuthor::comments_on_posts_with_where_default_scope).count(&tx).await.unwrap();
    check("L1451", &count);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_unscope_should_affect_to_through_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = HtAuthor::find(2, &tx).await.unwrap();
    let comments = mary.related(HtAuthor::unordered_comments).order_by(t3::Comment::id).all(&tx).await;
    check("L1514", &relation("Comment", &comments));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_left_joined_same_table_with_through_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = HtAuthor::find(2, &tx).await.unwrap();
    let rows = mary.related(HtAuthor::comments).left_join(t3::Comment::post).order_by(t3::Comment::id).all(&tx).await;
    check("L1510", &relation("Comment", &rows));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorphic_source() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = HtTag::find(1, &tx).await.unwrap();
    let post = general.assoc(HtTag::tagged_posts).create(HtPost::new().title("foo").body("bar"), &tx).await.unwrap();
    let reloaded = HtPost::find(post.id, &tx).await.unwrap();
    let tags = reloaded.related(HtPost::tags).order_by(HtTag::id).all(&tx).await;
    check("L1328", &relation("Tag", &tags));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorhic_join_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let zine = HtZine::new().create(&tx).await.unwrap();
    // `assert_nothing_raised { zine.polymorphic_humans.build.save! }`: it is the `unwrap`.
    zine.assoc(HtZine::polymorphic_humans).create(HtHuman::new(), &tx).await.unwrap();
    check("L1336", &zine.related(HtZine::polymorphic_humans).count(&tx).await.unwrap());
    check("L1337", &zine.related(HtZine::interests).count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_explicitly_joining_join_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let blackbeard = HtOwner::find(1, &tx).await.unwrap();
    // `owner.toys.with_pet`: the order is the pets' (`pets.name desc`), then the toy's key.
    let joined = blackbeard.related(HtOwner::toys).join(HtToy::pet).order_by(HtToy::toy_id).all(&tx).await;
    check("L1323", &relation("Toy", &joined));
}

// ---- the other scopes and writers -----------------------------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_do_not_cache_association_reader_if_the_though_method_has_default_scopes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = HtMember::new().create(&tx).await.unwrap();
    let club = HtClub::new().create(&tx).await.unwrap();
    HtTenantMembership::new().member_id(member.id).club_id(club.id).create(&tx).await.unwrap();
    set_current_member(Some(*member.id.get()));
    let clubs = member.related(HtMember::tenant_clubs).order_by(HtClub::id).all(&tx).await;
    check("L1488", &relation("Club", &clubs));
    set_current_member(None);
    let other_member = HtMember::new().create(&tx).await.unwrap();
    let other_club = HtClub::new().create(&tx).await.unwrap();
    HtTenantMembership::new().member_id(other_member.id).club_id(other_club.id).create(&tx).await.unwrap();
    let clubs = other_member.related(HtMember::tenant_clubs).order_by(HtClub::id).all(&tx).await;
    check("L1500", &relation("Club", &clubs));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_update_ids_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = HtAuthor::new().name("Bill").create(&tx).await.unwrap();
    let category = HtCategory::find(1, &tx).await.unwrap();
    author.assoc(HtAuthor::special_categories_with_condition).set_ids([category.id], &tx).await.unwrap();
    author.assoc(HtAuthor::nonspecial_categories_with_condition).set_ids([category.id], &tx).await.unwrap();
    let special = author.related(HtAuthor::special_categories_with_condition).select(HtCategory::id).all(&tx).await.unwrap();
    check("L1568", &special);
    let nonspecial = author.related(HtAuthor::nonspecial_categories_with_condition).select(HtCategory::id).all(&tx).await.unwrap();
    check("L1569", &nonspecial);
    author.assoc(HtAuthor::nonspecial_categories_with_condition).set_ids::<_, Id<HtCategory>>([], &tx).await.unwrap();
    let author = HtAuthor::find(*author.id.get(), &tx).await.unwrap();
    let special = author.related(HtAuthor::special_categories_with_condition).select(HtCategory::id).all(&tx).await.unwrap();
    check("L1574", &special);
    let nonspecial = author.related(HtAuthor::nonspecial_categories_with_condition).select(HtCategory::id).all(&tx).await.unwrap();
    check("L1575", &nonspecial);
}

/// `posts(:welcome).author_address_extra_with_address`: a through over two `belongs_to`; the
/// `includes` in the first link's scope loads nothing the relation reads.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_includes_in_through_association_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = HtPost::find(1, &tx).await.unwrap();
    let (rows, sql) = capture(welcome.related(HtPost::author_address_extra_with_address).all(&tx)).await;
    check_relation_sql("L1393", &sql);
    check("L1393/1:refute", &rows.unwrap().is_empty());
}

// ---- a through built from a relation with conditions, and a sum over a doubled join ---------------------

/// `books(:awdr).subscribers.where(nick: "marklazz").build`: the block's value is an unsaved
/// `Subscriber` (`id` nil, `books_count` and `update_count` 0); `relation.build` answers a `Built`,
/// the values it holds and no record, so there is no value to compare.
#[tokio::test]
async fn associations__has_many_through_associations__test_build_a_model_from_hm_through_association_with_where_clause() {
    if gap("built-record-value") {
        return;
    }
    unreachable!("known gap: built-record-value");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_where_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1, &tx).await.unwrap();
    let draft = awdr
        .related(t4::Book::subscribers)
        .filter(t4::Subscriber::nick.eq("marklazz"))
        .scope_for_create();
    check("L1079", &draft.get(t4::Subscriber::nick));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_multiple_where_clauses() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1, &tx).await.unwrap();
    let draft = awdr
        .related(t4::Book::subscribers)
        .filter(t4::Subscriber::nick.eq("marklazz"))
        .filter(t4::Subscriber::name.eq("Marcelo Giorgi"))
        .scope_for_create();
    check("L1084", &draft.get(t4::Subscriber::nick));
    check("L1085", &draft.get(t4::Subscriber::name));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_associations_sum_on_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post1 = HmtPost::new().title("active").body("sample").create(&tx).await.unwrap();
    let post2 = HmtPost::new().title("inactive").body("sample").create(&tx).await.unwrap();
    let mut people = Vec::new();
    for (name, followers) in [("aaron", 1), ("schmit", 2), ("bill", 3), ("cal", 4)] {
        people.push(HmtPerson::new().first_name(name).followers_count(followers).create(&tx).await.unwrap());
    }
    for post in [&post1, &post2] {
        for person in &people {
            HmtReader::new().post_id(post.id).person_id(person.id).create(&tx).await.unwrap();
        }
    }
    let active = || {
        HmtPerson::query()
            .join(HmtPerson::readers)
            .join(HmtPerson::posts)
            .distinct()
            .filter(HmtPost::title.eq("active"))
    };
    let loaded = active().order_by(HmtPerson::id).all(&tx).await.unwrap();
    check("L1367", &loaded.iter().map(|p| p.followers_count.map(i64::from)).sum::<Option<i64>>());
    check("L1368", &active().sum(HmtPerson::followers_count, &tx).await.unwrap());
    check("L1369", &active().sum(HmtPerson::followers_count, &tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_deleting_from_has_many_through_a_belongs_to_should_not_try_to_update_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = HtPost::find(1, &tx).await.unwrap();
    let address = HtAuthorAddress::find(1, &tx).await.unwrap();
    let (_, sql) = capture(post.related(HtPost::author_addresses).all(&tx)).await;
    check_relation_sql("L1246", &sql);
    // The delete goes through the `belongs_to` and moves no counter. `post[:author_count]` (L1248,
    // nil) is an attribute the typed post does not have, and the lint refuses a literal `None`.
    post.assoc(HtPost::author_addresses).delete(&address, &tx).await.unwrap();
}

/// `Person.create! first_name: "Sarah", primary_contact_id: susan.id, ..`: `agents_of_agents` is
/// `agents` through `agents`, `people` read twice. The `setup`'s dummy person takes id 4.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_has_many_association_to_self() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    HmtPerson::new().first_name("gummy").create(&tx).await.unwrap();
    let susan = HmtPerson::find(3, &tx).await.unwrap();
    let sarah = HmtPerson::new()
        .first_name("Sarah")
        .primary_contact_id(*susan.id.get())
        .gender("F")
        .number1_fan_id(1)
        .create(&tx)
        .await
        .unwrap();
    HmtPerson::new()
        .first_name("John")
        .primary_contact_id(*sarah.id.get())
        .gender("M")
        .number1_fan_id(1)
        .create(&tx)
        .await
        .unwrap();
    let agents = sarah.related(HmtPerson::agents).order_by(HmtPerson::id).all(&tx).await.unwrap();
    check("L985", &agents);
    // `susan.agents.flat_map(&:agents).sort` is `susan.agents_of_agents.sort` (by id).
    let direct = susan.related(HmtPerson::agents_of_agents).order_by(HmtPerson::id).all(&tx).await.unwrap();
    check("L986", &direct);
}

// ---- recorded gaps (research/orm-eval/state/GAPS-PP.md) ---------------------------------------------------

/// the only recorded assertion is `assert_no_queries` around loaded accessors (D178).
#[tokio::test]
async fn associations__has_many_through_associations__test_preload_multiple_instances_of_the_same_record() {
    if gap("no-queries-type-guaranteed") {
        return;
    }
    unreachable!("known gap: no-queries-type-guaranteed");
}

/// `authors(:mary).comments.merge(Post.joins(:comments))`: `merge_joined` takes a query of a table the receiving query's scope holds, and `related` of a through is a query of the target alone (the through table is not in its scope).
#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_joins() {
    if gap("merge-through-scope") {
        return;
    }
    unreachable!("known gap: merge-through-scope");
}

/// as `test_through_association_with_joins`, with `left_joins`.
#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_left_joins() {
    if gap("merge-through-scope") {
        return;
    }
    unreachable!("known gap: merge-through-scope");
}

/// `company.special_developers.where.not("contracts.id": nil)` and the `where.not("developers.id": nil)` scope of `special_contracts`: a relation scope and a `related` query hold the target's columns only, so a condition on the through table (or on the target from the join model's scope) has no typed spelling.
#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_through_scope_and_nested_where() {
    if gap("through-table-condition") {
        return;
    }
    unreachable!("known gap: through-table-condition");
}

/// `Cpk::Tag has_many :orders, through: :order_tags` over composite keys.
#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all_on_composite_primary_key_model() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

/// `Cpk::Order` / `Cpk::OrderTag` relations over a composite key.
#[tokio::test]
async fn associations__has_many_through_associations__test_composite_primary_key_join_table() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

/// `Reference.before_destroy` writes `person.update comments:`; a hook gets no executor, so it cannot run a typed write.
#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_destroy() {
    if gap("callback-chain") {
        return;
    }
    unreachable!("known gap: callback-chain");
}

/// `before_add` / `after_add` / `before_remove` / `after_remove` are not declared on a collection.
#[tokio::test]
async fn associations__has_many_through_associations__test_association_callback_ordering() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

/// `author.comments.ratings.to_sql`: `related` of a through answers a `Query` of the target, which has no association of its own.
#[tokio::test]
async fn associations__has_many_through_associations__test_merge_join_association_with_has_many_through_association_proxy() {
    if gap("merge-through-proxy") {
        return;
    }
    unreachable!("known gap: merge-through-proxy");
}

/// `posts_with_no_comments` (`includes(:comments).where("comments.id" => nil)`, a typed `left_join` + `is_null`) read through a `through` by `related`, `with` and `eager_load`.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_includes() {
    // `posts_with_no_comments_2`'s scope joins the comments (`-> { where("comments.id" => nil).includes(:comments) }`
    // reads the same rows): read through a `through` by `related`, `with` and `eager_load`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = JsAuthor::query().last(&tx).await.unwrap().unwrap();
    let related = author.related(JsAuthor::lazy_readers_skimmers_or_not_2).all(&tx).await;
    check("L1122", &relation("LazyReader", &related));
    let preloaded = JsAuthor::query()
        .with(JsAuthor::lazy_readers_skimmers_or_not_2)
        .last(&tx)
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
    let eager = JsAuthor::query()
        .eager_load(JsAuthor::lazy_readers_skimmers_or_not_2)
        .last(&tx)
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
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_joins() {
    // `posts_with_no_comments_2`'s scope joins the comments (`-> { left_joins(:comments).where("comments.id": nil) }`): read through a `through` by `related`, `with` and `eager_load`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = JsAuthor::query().last(&tx).await.unwrap().unwrap();
    let related = author.related(JsAuthor::lazy_readers_skimmers_or_not_3).all(&tx).await;
    check("L1129", &relation("LazyReader", &related));
    let preloaded = JsAuthor::query()
        .with(JsAuthor::lazy_readers_skimmers_or_not_3)
        .last(&tx)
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
        .last(&tx)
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
async fn associations__has_many_through_associations__test_duplicated_has_many_through_with_through_scope_with_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(Id::new(1), &tx).await.unwrap();
    let thinking = k::Post::find(Id::new(2), &tx).await.unwrap();
    let technology = k::Category::find(Id::new(2), &tx).await.unwrap();
    let created = k::Categorization::new()
        .author_id(Some(david.id))
        .post_id(Some(thinking.id))
        .category_id(Some(technology.id))
        .create(&tx)
        .await
        .unwrap();
    let preloaded = k::Author::query()
        .with(k::Author::general_posts)
        .with(k::Author::general_categorizations)
        .first(&tx)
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
        .first(&tx)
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
        .with(k::Author::general_categorizations)
        .with(k::Author::general_posts)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1142",
        &relation("Post", &Ok::<_, loco_orm::Error>(preloaded.general_posts().to_vec())),
    );
    let eager = k::Author::query()
        .eager_load(k::Author::general_categorizations)
        .eager_load(k::Author::general_posts)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1143",
        &relation("Post", &Ok::<_, loco_orm::Error>(eager.general_posts().to_vec())),
    );
    if created.author_id != Some(david.id) {
        panic!("the created categorization lost its author");
    }
}

/// `for_first_author` joins `posts`, which the through chain already reads: the scope's join is read
/// under the alias `posts_comments` and its condition keeps naming `posts`, as Rails writes it.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_has_joined_same_table_with_parent_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = JsAuthor::query()
        .join(JsAuthor::comments_for_first_author)
        .take(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1506", &found);
}

/// `users[0].family_members`: `family_trees` is read twice and both reads carry `where(token: nil)`; the earlier read is aliased and keeps its scope.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_should_respect_table_alias() {
    // `has_many :family_members, through: :family` (a `has_one` through `family_tree`) reads
    // `family_trees` twice, and both reads carry `where(token: nil)`: the earlier read is aliased.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let family = JsFamily::new().create(&tx).await.unwrap();
    let mut users = Vec::new();
    for _ in 0..3 {
        users.push(JsUser::new().create(&tx).await.unwrap());
    }
    let mut trees = Vec::new();
    for (user, token) in [(0, None), (1, None), (2, Some("wat".to_owned()))] {
        trees.push(
            JsFamilyTree::new()
                .member_id(Some(users[user].id))
                .family_id(Some(family.id))
                .token(token)
                .create(&tx)
                .await
                .unwrap(),
        );
    }
    let first = users[0].related(JsUser::family_members).all(&tx).await.unwrap();
    check("L1528", &first.len());
    let third = users[2].related(JsUser::family_members).all(&tx).await.unwrap();
    check("L1529", &third.len());
}

/// `Category.create!(authors: [..])`: `Graph::has_many` takes `R: Owns`, the macro emits `Owns` only for a relation without `through`, so a through collection cannot join a graph.
#[tokio::test]
async fn associations__has_many_through_associations__test_create_bang_should_raise_exception_when_join_record_has_errors() {
    if gap("autosave-through") {
        return;
    }
    unreachable!("known gap: autosave-through");
}

/// as `..create_bang_should_raise_exception_when_join_record_has_errors`.
#[tokio::test]
async fn associations__has_many_through_associations__test_save_bang_should_raise_exception_when_join_record_has_errors() {
    if gap("autosave-through") {
        return;
    }
    unreachable!("known gap: autosave-through");
}

/// as `..create_bang_should_raise_exception_when_join_record_has_errors`.
#[tokio::test]
async fn associations__has_many_through_associations__test_save_returns_falsy_when_join_record_has_errors() {
    if gap("autosave-through") {
        return;
    }
    unreachable!("known gap: autosave-through");
}

/// two unsaved sections reached from two unsaved parents (`Seminar`, `Session`): a `Graph` is a tree, one record cannot be a child of two graphs.
#[tokio::test]
async fn associations__has_many_through_associations__test_circular_autosave_association_correctly_saves_multiple_records() {
    if gap("graph-shared-parent") {
        return;
    }
    unreachable!("known gap: graph-shared-parent");
}

/// `before_add` / `after_add` on a collection are not declared.
#[tokio::test]
async fn associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

/// `Sharded::BlogPost has_many :tags, through:` over `query_constraints`.
#[tokio::test]
async fn associations__has_many_through_associations__test_post_has_many_tags_through_association_with_composite_query_constraints() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

/// `Sharded::Tag has_many :blog_posts, through:` over `query_constraints`.
#[tokio::test]
async fn associations__has_many_through_associations__test_tags_has_manu_posts_through_association_with_composite_query_constraints() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

/// `Cpk::BookWithOrderAgreements`: `has_many :order_agreements` over a composite foreign key.
#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_stale_target() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

/// `Cpk::OrderWithSingularBookChapters`: a `has_one` and `has_many` through over composite keys.
#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_association_build_through_singular() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

/// `Category.create(name: "Fishing", authors: [Author.first])` with an invalid join record.
#[tokio::test]
async fn associations__has_many_through_associations__test_create_should_not_raise_exception_when_join_record_has_errors() {
    if gap("autosave-through") {
        return;
    }
    unreachable!("known gap: autosave-through");
}

/// `Club.has_many :special_favorites, through: :distinct_memberships` (`-> { distinct }`): the
/// head's scope only gives a `distinct`; a link before it does not.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_should_not_be_fully_merged() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = HtClub::new().create(&tx).await.unwrap();
    let (_, sql) = capture(club.related(HtClub::special_favorites).all(&tx)).await;
    let distinct = sql.statements.iter().any(|s| s.to_uppercase().contains("DISTINCT")).then_some(true);
    check("L1474", &distinct);
}

/// `post.people = [person]` on a new post, then `post.save`.
#[tokio::test]
async fn associations__has_many_through_associations__test_both_parent_ids_set_when_saving_new() {
    if gap("autosave-through") {
        return;
    }
    unreachable!("known gap: autosave-through");
}
