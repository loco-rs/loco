//! `associations/has_many_through_associations_test.rb`: the rows of unit T4 (D179).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::c2::CPost;
use loco_orm_conformance::ar::assoc::t1::hmt::Person as HmtPerson;
use loco_orm_conformance::ar::assoc::{t3, t4};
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
    check("L1047", &(after_set == vec![second] && after_clear.is_empty()));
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
    check("L753", &(before + 1 == after).then_some(after));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_invalid_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let before = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    let invalid = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    let after = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    invalid.unwrap_err();
    check("L774", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_bang_and_invalid_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let before = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    let invalid = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    let after = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    invalid.unwrap_err();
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
        .join(t4::Author::lazy_readers_skimmers_or_not)
        .with(t4::Author::lazy_readers_skimmers_or_not)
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
    let last = t4::TaggedPost::query().order_by(t4::TaggedPost::id).last(&tx).await.unwrap().unwrap();
    let read = last.related(t4::TaggedPost::tags).all(&tx).await;
    check("L1149", &relation("Tag", &read));
    let preloaded = t4::TaggedPost::query().with(t4::TaggedPost::tags).order_by(t4::TaggedPost::id).last(&tx).await.unwrap().unwrap();
    check("L1150", &relation("Tag", &Ok::<_, loco_orm::Error>(preloaded.tags().to_vec())));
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
    // Only `assert_no_queries` over `posts.each(&:author_favorites_with_scope)` is recorded: a loaded accessor is sync by type (D178).
    if gap("no-queries-type-guaranteed") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_sti_middle_relation() {
    // `Membership` stores an integer enum in `type`; a discriminator is a text `#[db_enum]`.
    if gap("sti-integer-discriminator") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_multiple_instances_of_the_same_record() {
    // Only `assert_no_queries { preloaded_clubs.each(&:membership) }` is recorded: a loaded accessor is sync by type (D178).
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
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete() {
    // `Tagging belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`: `counter_cache` is read from a `belongs_to` relation attribute only (`loco-orm-macros` option parser); a `#[morph_to]` field carries none.
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_destroy() {
    // As `test_update_counter_caches_on_delete` (`tags_with_destroy_count`).
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_nullify() {
    // As `test_update_counter_caches_on_delete` (`tags_with_nullify_count`).
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_replace_association() {
    // As `test_update_counter_caches_on_delete` (`tags_count` after `tagged_posts = []`).
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy() {
    // As `test_update_counter_caches_on_delete` (`tag.tagged_posts.destroy(post)`).
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy_with_indestructible_through_record() {
    // As `test_update_counter_caches_on_delete` (`indestructible_tags_count`).
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_association_callback_ordering() {
    // `before_add` / `after_add` / `before_remove` / `after_remove` on a collection are not declared (no such option in `loco-orm-macros`, none in `loco-orm/src`).
    if gap("association-callbacks") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_has_many_through_with_conditions_should_not_preload() {
    // `assert_not_called(Preloader, :new)`: there is no preloader object to spy on; `ids` is one statement.
    if gap("preloader-spy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_uses_the_through_model_to_create_transactions() {
    // `assert_called(Reader, :transaction)` spies on a Ruby class method of the join model; a write opens its transaction in `in_tx!` with nothing to count.
    if gap("callback-chain") {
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
async fn associations__has_many_through_associations__test_collection_singular_ids_through_setter_raises_exception_when_invalid_ids_set() {
    // `essay_category_ids = [name, ..]` finds the categories by the source `belongs_to`'s `primary_key: :name`; `set_ids` finds by the target's own key (`write/assoc.rs` `find_many`), whose type here is `Id<Category>`.
    if gap("ids-writer-source-column") {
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
    // `has_many :posts_with_no_comments, -> { where("comments.id" => nil).includes(:comments) }` read by preload and eager load: a scope that joins is owner-shaped (`load.rs` `hop_scope_of`) and refused by `with`.
    if gap("association-scope-joins") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_joins() {
    // `-> { left_joins(:comments).where("comments.id": nil) }` read by preload and eager load: a scope that joins is owner-shaped (`load.rs` `hop_scope_of`) and refused by `with`.
    if gap("association-scope-joins") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_duplicated_has_many_through_with_through_scope_with_joins() {
    // `general_categorizations` scopes `joins(:category)`, then `general_posts` goes through it: a scope that joins is owner-shaped (`load.rs` `hop_scope_of`) and refused by `with`.
    if gap("association-scope-joins") {
        return;
    }
}
