//! `associations/has_many_through_associations_test.rb`: the rows of unit T4 (D179).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::c2::CPost;
use loco_orm_conformance::ar::js::JsAuthor;
use loco_orm_conformance::ar::assoc::t1::hmt::Person as HmtPerson;
use loco_orm_conformance::ar::assoc::{en, o1, t3, t4};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays, ..`
const FIXTURES: &[&str] = &[
    "posts", "readers", "people", "comments", "authors", "categories", "taggings", "tags", "owners",
    "pets", "toys", "jobs", "references", "companies", "members", "author_addresses", "subscribers",
    "books", "subscriptions", "developers", "categorizations", "essays", "categories_posts",
    "clubs", "memberships", "organizations", "author_favorites",
];

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_create_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1, &tx).await.unwrap();
    let bob = awdr
        .assoc(t4::Book::subscribers)
        .create(t4::Subscriber::new().nick("bob"), &tx)
        .await
        .unwrap();
    // The returned row is the insert; the join row's counter cache moved `books_count` on the
    // stored row, which Rails mirrors in memory.
    let stored = t4::Subscriber::find(bob.nick.clone(), &tx).await.unwrap();
    check("L65", &stored);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing_with_nonstandard_primary_key_on_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2, &tx).await.unwrap();
    let general = t4::Category::query().filter(t4::Category::name.eq("General")).first(&tx).await.unwrap().unwrap();
    t4::Categorization::new()
        .author_id(mary.id)
        .named_category_name(general.name.clone())
        .create(&tx)
        .await
        .unwrap();
    let first = mary.related(t4::Author::named_categories).first(&tx).await.unwrap();
    check("L991", &first);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_create_with_nonstandard_primary_key_on_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2, &tx).await.unwrap();
    let category = mary
        .assoc(t4::Author::named_categories)
        .create(t4::Category::new().name("Primary"), &tx)
        .await
        .unwrap();
    let joined = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(mary.id))
        .filter(t4::Categorization::named_category_name.eq(category.name.clone()))
        .exists(&tx)
        .await
        .unwrap();
    check("L1005", &joined);
    let all = mary.related(t4::Author::named_categories).order_by(t4::Category::id).all(&tx).await;
    check("L1006", &relation("Category", &all));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_delete_with_nonstandard_primary_key_on_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2, &tx).await.unwrap();
    let category = mary
        .assoc(t4::Author::named_categories)
        .create(t4::Category::new().name("Primary"), &tx)
        .await
        .unwrap();
    mary.assoc(t4::Author::named_categories).delete(&category, &tx).await.unwrap();
    let joined = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(mary.id))
        .filter(t4::Categorization::named_category_name.eq(category.name.clone()))
        .exists(&tx)
        .await
        .unwrap();
    check("L1020", &joined);
    let left = mary.related(t4::Author::named_categories).all(&tx).await;
    check("L1021", &relation("Category", &left));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter_with_string_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1, &tx).await.unwrap();
    let second = t4::Subscriber::find("webster132".to_owned(), &tx).await.unwrap();
    awdr.assoc(t4::Book::subscribers).set_ids(["webster132".to_owned()], &tx).await.unwrap();
    let after_set = awdr.related(t4::Book::subscribers).all(&tx).await.unwrap();
    awdr.assoc(t4::Book::subscribers).set_ids(Vec::<String>::new(), &tx).await.unwrap();
    let after_clear = awdr.related(t4::Book::subscribers).all(&tx).await.unwrap();
    if !after_clear.is_empty() {
        panic!("`subscriber_ids = []` left {} subscribers", after_clear.len());
    }
    check("L1047", &(after_set == vec![second]));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_has_one_reflection() {
    // `has_many :very_special_comments, through: :posts` over a `has_one` source.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t3::Author::find(1, &tx).await.unwrap();
    let comments = david.related(t3::Author::very_special_comments).all(&tx).await;
    check("L971", &relation("VerySpecialComment", &comments));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_with_through_having_conditions() {
    // `impatient_people` is through `skimmers` (`where skimmer: true`): the join row carries it.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = t4::Post::find(2, &tx).await.unwrap();
    let before = thinking.related(t4::Post::impatient_people).count(&tx).await.unwrap();
    thinking
        .assoc(t4::Post::impatient_people)
        .create(t4::ReaderPerson::new().first_name("foo"), &tx)
        .await
        .unwrap();
    let after = thinking.related(t4::Post::impatient_people).count(&tx).await.unwrap();
    if after != before + 1 {
        panic!("impatient_people went from {before} to {after}");
    }
    check("L753", &after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_invalid_options() {
    // `create` raises nothing and answers the unsaved record: the invalid row comes back as a
    // value that is read, and the association is unchanged.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let before = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    let outcome = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    if outcome.is_ok() {
        panic!("a developer named `0` was saved");
    }
    let after = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    check("L774", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_bang_and_invalid_options() {
    // `create!` raises `RecordInvalid`, which is `Error::Validation` and nothing else.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let before = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    let raised = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await.unwrap_err();
    let after = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    if !matches!(raised, loco_orm::Error::Validation(_)) {
        panic!("expected a validation error, got {raised:?}");
    }
    check("L784", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let pushed = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    check_err("L794", &pushed);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_join_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    // A new developer, then a stored one: both fail on the join row.
    let created = firm.assoc(t4::Company::strict_developers).create(t4::Developer::new().name("lifo"), &tx).await;
    check_err("L803", &created);
    let lifo = t4::Developer::new().name("lifo").create(&tx).await.unwrap();
    let pushed = firm.assoc(t4::Company::strict_developers).push(&lifo, &tx).await;
    check_err("L808", &pushed);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_polymorphic_with_primary_key_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t4::Author::find(1, &tx).await.unwrap();
    let general = t4::Category::query().filter(t4::Category::name.eq("General")).first(&tx).await.unwrap().unwrap();
    let categories = david.related(t4::Author::essay_categories).all(&tx).await;
    check("L1154", &relation("Category", &categories));
    let joined = t4::Author::query()
        .join(t4::Author::essay_categories)
        .filter(t4::Category::id.eq(general.id))
        .first(&tx)
        .await
        .unwrap();
    check("L1157", &joined);
    let owners = david.related(t4::Author::essay_owners).all(&tx).await;
    check("L1159", &relation("Owner", &owners));
    let by_owner = t4::Author::query()
        .join(t4::Author::essay_owners)
        .filter(t4::Owner::name.eq("blackbeard"))
        .first(&tx)
        .await
        .unwrap();
    check("L1162", &by_owner);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_source_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = t4::Author::query().order_by(t4::Author::id).first(&tx).await.unwrap().unwrap();
    let read = first.related(t4::Author::lazy_readers_skimmers_or_not).all(&tx).await;
    check("L1115", &relation("LazyReader", &read));
    let preloaded = t4::Author::query()
        .with(t4::Author::lazy_readers_skimmers_or_not)
        .order_by(t4::Author::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1116", &relation("LazyReader", &Ok::<_, loco_orm::Error>(preloaded.lazy_readers_skimmers_or_not().to_vec())));
    let eager = t4::Author::query()
        .eager_load(t4::Author::lazy_readers_skimmers_or_not)
        .order_by(t4::Author::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1117", &relation("LazyReader", &Ok::<_, loco_orm::Error>(eager.lazy_readers_skimmers_or_not().to_vec())));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_polymorphic_with_rewhere() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = t4::TaggedPost::new().title("Tagged").body("Post").create(&tx).await.unwrap();
    post.assoc(t4::TaggedPost::tags).create(t4::Tag::new().name("Tag"), &tx).await.unwrap();
    let preloaded = t4::TaggedPost::query().with(t4::TaggedPost::tags).order_by(t4::TaggedPost::id).last(&tx).await.unwrap().unwrap();
    check("L1149", &relation("Tag", &Ok::<_, loco_orm::Error>(preloaded.tags().to_vec())));
    let eager = t4::TaggedPost::query().eager_load(t4::TaggedPost::tags).order_by(t4::TaggedPost::id).last(&tx).await.unwrap().unwrap();
    check("L1150", &relation("Tag", &Ok::<_, loco_orm::Error>(eager.tags().to_vec())));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associating_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails' `setup` creates a dummy `Person` to force the column loads; the recorded ids follow it.
    HmtPerson::new().first_name("gummy").create(&tx).await.unwrap();
    let thinking = CPost::find(2, &tx).await.unwrap();
    // `posts(:thinking).people << new_person` saves the person and its join row. Rails' query
    // counts (`assert_queries_count(1, 0, 4, 1)`) include a savepoint and its release, which a
    // plain pair of inserts here does not send, so only the association read is asserted.
    thinking.assoc(CPost::people).create(HmtPerson::new().first_name("bob"), &tx).await.unwrap();
    let people = thinking.related(CPost::people).order_by(HmtPerson::id).all(&tx).await;
    check("L346", &relation("Person", &people));
}

// ---- rows that stop on a recorded gap (GAPS-PP) --------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_joins() {
    // `authors(:mary).comments.merge(Post.joins(:comments))`: `comments` is joined by the through relation and again by the merged query; a table is joined once (SPEC §4.4 TODO, no join alias).
    if gap("merge-join-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_left_joins() {
    // As `test_through_association_with_joins`, with `left_joins`.
    if gap("merge-join-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_through_scope_and_nested_where() {
    // `has_many :special_contracts, -> { includes(:special_developer).where.not("developers.id": nil) }`: a scope that joins is owner-shaped (`load.rs` `hop_scope_of`, D121) and a through read over it is refused.
    if gap("association-scope-joins") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_with_nested_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = o1::Post::query()
        .filter(o1::Post::id.in_list([Id::new(1), Id::new(2)]))
        .with(o1::Post::author)
        .with(o1::Post::author_favorites_with_scope)
        .order_by(o1::Post::id)
        .all(&tx)
        .await
        .unwrap();
    // Inside `assert_no_queries`: `assert_equal 1, posts[0].author_favorites_with_scope.length`.
    check("L93/0:assert_equal", &posts[0].author_favorites_with_scope().len());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_sti_middle_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = en::EnClub::new()
        .name("Aaron cool banana club")
        .create(&tx)
        .await
        .unwrap();
    let member1 = en::EnMember::new().name("Aaron").create(&tx).await.unwrap();
    let member2 = en::EnMember::new().name("Cat").create(&tx).await.unwrap();
    // The middle rows are two subtypes of one integer-discriminated family.
    en::EnSuperMembership::new()
        .club_id(club.id.into_inner())
        .member_id(member1.id)
        .create(&tx)
        .await
        .unwrap();
    en::EnCurrentMembership::new()
        .club_id(club.id)
        .member_id(member2.id)
        .create(&tx)
        .await
        .unwrap();
    let club1 = en::EnClub::filter(en::EnClub::id.eq(club.id))
        .with(en::EnClub::members)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut members = club1.members().to_vec();
    members.sort_by_key(|m| m.id.into_inner());
    check("L116", &members);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_multiple_instances_of_the_same_record() {
    // Only `assert_no_queries { preloaded_clubs.each(&:membership) }` is recorded and nothing is asserted inside the block (the trace's nested list holds only the capture's own): a loaded accessor is sync by type (D178, D182).
    if gap("no-queries-type-guaranteed") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_both_parent_ids_set_when_saving_new() {
    // `post.people = [person]` on a new post then `save`: `Graph::has_many` takes a relation that is `Owns` (`write/graph.rs`), and the macro emits `Owns` only for a relation without `through` (`loco-orm-macros` `ThroughJoin` arm), so a through collection cannot join a graph.
    if gap("autosave-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all_on_composite_primary_key_model() {
    // `Cpk::Tag` / `Cpk::Order` have composite keys; `Keyed` is a single-column key (`model.rs` TODO(spec §2.2)).
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_composite_primary_key_join_table() {
    // `Cpk::Order` / `Cpk::OrderTag` have composite keys; `Keyed` is a single-column key (`model.rs` TODO(spec §2.2)).
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_destroy() {
    // `Reference.before_destroy` writes `person.update comments:`; a hook gets a bare `Executor` (`Callbacks::after_write<E: Executor>`), which cannot run a typed write (`Primary` + `InTransaction`).
    if gap("callback-chain") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_destroy() {
    // As `test_update_counter_caches_on_delete` (`tags_with_destroy_count`).
    if gap("has-many-counter-cache") {
        return;
    }
    unreachable!("known gap: has-many-counter-cache");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_nullify() {
    // As `test_update_counter_caches_on_delete` (`tags_with_nullify_count`).
    if gap("has-many-counter-cache") {
        return;
    }
    unreachable!("known gap: has-many-counter-cache");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_replace_association() {
    // As `test_update_counter_caches_on_delete` (`tags_count` after `tagged_posts = []`).
    if gap("through-polymorphic-source") {
        return;
    }
    unreachable!("known gap: through-polymorphic-source");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy() {
    // As `test_update_counter_caches_on_delete` (`tag.tagged_posts.destroy(post)`).
    if gap("through-polymorphic-source") {
        return;
    }
    unreachable!("known gap: through-polymorphic-source");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy_with_indestructible_through_record() {
    // As `test_update_counter_caches_on_delete` (`indestructible_tags_count`).
    if gap("has-many-counter-cache") {
        return;
    }
    unreachable!("known gap: has-many-counter-cache");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_association_callback_ordering() {
    // `before_add` / `after_add` / `before_remove` / `after_remove` on a collection are not declared (no such option in `loco-orm-macros`, none in `loco-orm/src`).
    if gap("association-callbacks") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_merge_join_association_with_has_many_through_association_proxy() {
    // `author.comments.ratings.to_sql`: a relation chained off a through proxy (`related` answers a `Query` of the through target, which has no association of its own).
    if gap("merge-through-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_has_many_association_to_self() {
    // `agents_of_agents` visits `people` twice along one chain: probed, the read answers `Unsupported { feature: "a `through` relation that reaches one table twice needs an alias" }`.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_readonly_should_be_false() {
    // `record.readonly?`: a row is plain data with no readonly state (SPEC §11).
    if gap("readonly-records") {
        return;
    }
}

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

#[tokio::test]
async fn associations__has_many_through_associations__test_duplicated_has_many_through_with_through_scope_with_joins() {
    // `general_categorizations` scopes `joins(:category)`, then `general_posts` goes through it: a scope that joins is owner-shaped (`load.rs` `hop_scope_of`) and refused by `with`.
    if gap("association-scope-joins") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_new_by_building() {
    // `posts(:thinking).people.build(..)` then `post.save`: a built through record saved with its owner is the `autosave` graph (a through collection cannot join one, GAPS-PP `autosave-through`).
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_save_with_has_many_inverse() {
    // `post.people.build` then `person.save`: the join row comes from the owner's autosave of a built through record (`autosave`).
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_save_with_has_one_inverse() {
    // As `test_build_then_save_with_has_many_inverse` over `single_people`.
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_remove_then_save() {
    // `people.build`, `people.delete(built)` then `post.save!`: an in-memory target saved with its owner (`autosave`).
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_a_model_from_hm_through_association_with_where_clause() {
    // `books(:awdr).subscribers.where(nick: ..).build`: `ThroughManyOf` has no `build`, and a `where(..)` over a relation carries no attributes into a built record.
    if gap("through-build") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_where_clause() {
    // As `test_build_a_model_from_hm_through_association_with_where_clause`; the built record keeps `nick`.
    if gap("through-build") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_multiple_where_clauses() {
    // As `test_build_a_model_from_hm_through_association_with_where_clause`; the built record keeps `nick` and `name`.
    if gap("through-build") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_through_setter_raises_exception_when_invalid_ids_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t4::Author::find(1, &tx).await.unwrap();
    // `essay_category_ids = [general.name, "Unknown"]`: ids are the source's `primary_key: :name`.
    let set = david
        .assoc(t4::Author::essay_categories)
        .set_ids_by(t4::Category::name, ["General".to_owned(), "Unknown".to_owned()], &tx)
        .await;
    check_err("L1068", &set);
}
