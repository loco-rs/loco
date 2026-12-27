//! `associations/has_many_through_associations_test.rb`: the rows of unit T4 (D179).
use crate::common::relation;
use loco_orm_conformance::ar::assoc::c2::CPost;
use loco_orm_conformance::ar::assoc::t1::hmt::Person as HmtPerson;
use loco_orm_conformance::ar::assoc::{en, f1, o1, t3, t4};
use loco_orm_conformance::ar::rr::ReadonlyP;
use loco_orm_conformance::oracle::check_relation_sql;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays, ..`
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

async fn thinking(tx: &impl Executor) -> f1::Post {
    f1::Post::query()
        .filter(f1::Post::title.eq("So I was thinking"))
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

async fn people_names(post: &f1::Post, tx: &impl Executor) -> Vec<String> {
    post.related(f1::Post::people)
        .order(f1::Person::id)
        .all()
        .on(tx)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.first_name)
        .collect()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_create_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1).on(&tx).await.unwrap();
    let bob = awdr
        .assoc(t4::Book::subscribers)
        .create(t4::Subscriber::new().set(t4::Subscriber::nick, "bob"))
        .on(&tx)
        .await
        .unwrap();
    // The returned row is the insert; the join row's counter cache moved `books_count` on the
    // stored row, which Rails mirrors in memory.
    let stored = t4::Subscriber::find(bob.nick.clone())
        .on(&tx)
        .await
        .unwrap();
    check("L65", &stored);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing_with_nonstandard_primary_key_on_belongs_to(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2).on(&tx).await.unwrap();
    let general = t4::Category::query()
        .filter(t4::Category::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    t4::Categorization::new()
        .set(t4::Categorization::author_id, mary.id)
        .set(
            t4::Categorization::named_category_name,
            general.name.clone(),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let first = mary
        .related(t4::Author::named_categories)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L991", &first);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_create_with_nonstandard_primary_key_on_belongs_to(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2).on(&tx).await.unwrap();
    let category = mary
        .assoc(t4::Author::named_categories)
        .create(t4::Category::new().set(t4::Category::name, "Primary"))
        .on(&tx)
        .await
        .unwrap();
    let joined = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(mary.id))
        .filter(t4::Categorization::named_category_name.eq(category.name.clone()))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L1005", &joined);
    let all = mary
        .related(t4::Author::named_categories)
        .order(t4::Category::id)
        .all()
        .on(&tx)
        .await;
    check("L1006", &relation("Category", &all));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_delete_with_nonstandard_primary_key_on_belongs_to(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2).on(&tx).await.unwrap();
    let category = mary
        .assoc(t4::Author::named_categories)
        .create(t4::Category::new().set(t4::Category::name, "Primary"))
        .on(&tx)
        .await
        .unwrap();
    mary.assoc(t4::Author::named_categories)
        .delete(&category)
        .on(&tx)
        .await
        .unwrap();
    let joined = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(mary.id))
        .filter(t4::Categorization::named_category_name.eq(category.name.clone()))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L1020", &joined);
    let left = mary
        .related(t4::Author::named_categories)
        .all()
        .on(&tx)
        .await;
    check("L1021", &relation("Category", &left));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter_with_string_primary_keys(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1).on(&tx).await.unwrap();
    let second = t4::Subscriber::find("webster132".to_owned())
        .on(&tx)
        .await
        .unwrap();
    awdr.assoc(t4::Book::subscribers)
        .set_ids(["webster132".to_owned()])
        .on(&tx)
        .await
        .unwrap();
    let after_set = awdr
        .related(t4::Book::subscribers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    awdr.assoc(t4::Book::subscribers)
        .set_ids(Vec::<String>::new())
        .on(&tx)
        .await
        .unwrap();
    let after_clear = awdr
        .related(t4::Book::subscribers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    if !after_clear.is_empty() {
        panic!(
            "`subscriber_ids = []` left {} subscribers",
            after_clear.len()
        );
    }
    check("L1047", &(after_set == vec![second]));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_has_one_reflection() {
    // `has_many :very_special_comments, through: :posts` over a `has_one` source.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t3::Author::find(1).on(&tx).await.unwrap();
    let comments = david
        .related(t3::Author::very_special_comments)
        .all()
        .on(&tx)
        .await;
    check("L971", &relation("VerySpecialComment", &comments));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_with_through_having_conditions(
) {
    // `impatient_people` is through `skimmers` (`where skimmer: true`): the join row carries it.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = t4::Post::find(2).on(&tx).await.unwrap();
    let before = thinking
        .related(t4::Post::impatient_people)
        .count()
        .on(&tx)
        .await
        .unwrap();
    thinking
        .assoc(t4::Post::impatient_people)
        .create(t4::ReaderPerson::new().set(t4::ReaderPerson::first_name, "foo"))
        .on(&tx)
        .await
        .unwrap();
    let after = thinking
        .related(t4::Post::impatient_people)
        .count()
        .on(&tx)
        .await
        .unwrap();
    if after != before + 1 {
        panic!("impatient_people went from {before} to {after}");
    }
    check("L753", &after);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_invalid_options(
) {
    // `create` raises nothing and answers the unsaved record: the invalid row comes back as a
    // value that is read, and the association is unchanged.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1).on(&tx).await.unwrap();
    let before = firm
        .related(t4::Company::developers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let outcome = firm
        .assoc(t4::Company::developers)
        .create(t4::Developer::new().set(t4::Developer::name, "0"))
        .on(&tx)
        .await;
    if outcome.is_ok() {
        panic!("a developer named `0` was saved");
    }
    let after = firm
        .related(t4::Company::developers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L774", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_bang_and_invalid_options(
) {
    // `create!` raises `RecordInvalid`, which is `Error::Validation` and nothing else.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1).on(&tx).await.unwrap();
    let before = firm
        .related(t4::Company::developers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let raised = firm
        .assoc(t4::Company::developers)
        .create(t4::Developer::new().set(t4::Developer::name, "0"))
        .on(&tx)
        .await
        .unwrap_err();
    let after = firm
        .related(t4::Company::developers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    if !matches!(raised, loco_orm::Error::Validation(_)) {
        panic!("expected a validation error, got {raised:?}");
    }
    check("L784", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1).on(&tx).await.unwrap();
    let pushed = firm
        .assoc(t4::Company::developers)
        .create(t4::Developer::new().set(t4::Developer::name, "0"))
        .on(&tx)
        .await;
    check_err("L794", &pushed);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_join_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1).on(&tx).await.unwrap();
    // A new developer, then a stored one: both fail on the join row.
    let created = firm
        .assoc(t4::Company::strict_developers)
        .create(t4::Developer::new().set(t4::Developer::name, "lifo"))
        .on(&tx)
        .await;
    check_err("L803", &created);
    let lifo = t4::Developer::new()
        .set(t4::Developer::name, "lifo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let pushed = firm
        .assoc(t4::Company::strict_developers)
        .push(&lifo)
        .on(&tx)
        .await;
    check_err("L808", &pushed);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_polymorphic_with_primary_key_option(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t4::Author::find(1).on(&tx).await.unwrap();
    let general = t4::Category::query()
        .filter(t4::Category::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let categories = david
        .related(t4::Author::essay_categories)
        .all()
        .on(&tx)
        .await;
    check("L1154", &relation("Category", &categories));
    let joined = t4::Author::query()
        .joins(t4::Author::essay_categories)
        .filter(t4::Category::id.eq(general.id))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1157", &joined);
    let owners = david.related(t4::Author::essay_owners).all().on(&tx).await;
    check("L1159", &relation("Owner", &owners));
    let by_owner = t4::Author::query()
        .joins(t4::Author::essay_owners)
        .filter(t4::Owner::name.eq("blackbeard"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1162", &by_owner);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_source_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = t4::Author::query()
        .order(t4::Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let read = first
        .related(t4::Author::lazy_readers_skimmers_or_not)
        .all()
        .on(&tx)
        .await;
    check("L1115", &relation("LazyReader", &read));
    let preloaded = t4::Author::query()
        .includes(t4::Author::lazy_readers_skimmers_or_not)
        .order(t4::Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1116",
        &relation(
            "LazyReader",
            &Ok::<_, loco_orm::Error>(preloaded.lazy_readers_skimmers_or_not().to_vec()),
        ),
    );
    let eager = t4::Author::query()
        .eager_load(t4::Author::lazy_readers_skimmers_or_not)
        .order(t4::Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1117",
        &relation(
            "LazyReader",
            &Ok::<_, loco_orm::Error>(eager.lazy_readers_skimmers_or_not().to_vec()),
        ),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_polymorphic_with_rewhere(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = t4::TaggedPost::new()
        .set(t4::TaggedPost::title, "Tagged")
        .set(t4::TaggedPost::body, "Post")
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(t4::TaggedPost::tags)
        .create(t4::Tag::new().set(t4::Tag::name, "Tag"))
        .on(&tx)
        .await
        .unwrap();
    let preloaded = t4::TaggedPost::query()
        .includes(t4::TaggedPost::tags)
        .order(t4::TaggedPost::id)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1149",
        &relation("Tag", &Ok::<_, loco_orm::Error>(preloaded.tags().to_vec())),
    );
    let eager = t4::TaggedPost::query()
        .eager_load(t4::TaggedPost::tags)
        .order(t4::TaggedPost::id)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1150",
        &relation("Tag", &Ok::<_, loco_orm::Error>(eager.tags().to_vec())),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associating_new() {
    // On the pool, where a write opens its own transaction.
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();

    // Rails' `setup` creates a dummy `Person` to force the column loads; the recorded ids follow it.
    HmtPerson::new()
        .set(HmtPerson::first_name, "gummy")
        .create()
        .on(db)
        .await
        .unwrap();
    let (thinking, sql) = capture(CPost::find(2).on(db)).await;
    let thinking = thinking.unwrap();
    check("L329", &sql.statements.len());
    let (new_person, sql) =
        capture(async { HmtPerson::new().set(HmtPerson::first_name, "bob") }).await;
    check("L332", &sql.statements.len());
    // `<< new_person`: the person and its join row, in a savepoint. `push` takes stored rows, `create` a new one.
    let (person, sql, control) =
        capture_counted(thinking.assoc(CPost::people).create(new_person).on(db)).await;
    let person = person.unwrap();
    check("L338", &(sql.statements.len() + control));
    let (held, sql) = capture(thinking.assoc(CPost::people).contains(&person).on(db)).await;
    check("L342/2:assert", &held.unwrap());
    check("L342", &sql.statements.len());
    let thinking = thinking.reload().on(db).await.unwrap();
    let people = thinking
        .related(CPost::people)
        .order(HmtPerson::id)
        .all()
        .on(db)
        .await;
    check("L346", &relation("Person", &people));
}

// ---- rows that stop on a recorded gap (GAPS-PP) --------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_with_nested_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let posts = o1::Post::query()
        .filter(o1::Post::id.in_list([Id::new(1), Id::new(2)]))
        .preload(o1::Post::author)
        .preload(o1::Post::author_favorites_with_scope)
        .order(o1::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ((authors, favorites), sql) = capture(async {
        let authors: Vec<_> = posts.iter().filter_map(|post| post.author()).collect();
        let favorites: Vec<usize> = posts
            .iter()
            .map(|post| post.author_favorites_with_scope().len())
            .collect();
        (authors.len(), favorites)
    })
    .await;
    if authors != posts.len() {
        panic!("{authors} of {} authors are preloaded", posts.len());
    }
    check("L93", &sql.statements.len());
    check("L93/0:assert_equal", &favorites[0]);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_sti_middle_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = en::EnClub::new()
        .set(en::EnClub::name, "Aaron cool banana club")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let member1 = en::EnMember::new()
        .set(en::EnMember::name, "Aaron")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let member2 = en::EnMember::new()
        .set(en::EnMember::name, "Cat")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The middle rows are two subtypes of one integer-discriminated family.
    en::EnSuperMembership::new()
        .set(en::EnSuperMembership::club_id, club.id.into_inner())
        .set(en::EnSuperMembership::member_id, member1.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    en::EnCurrentMembership::new()
        .set(en::EnCurrentMembership::club_id, club.id)
        .set(en::EnCurrentMembership::member_id, member2.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let club1 = en::EnClub::filter(en::EnClub::id.eq(club.id))
        .includes(en::EnClub::members)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut members = club1.members().to_vec();
    members.sort_by_key(|m| m.id.into_inner());
    check("L116", &members);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_both_parent_ids_set_when_saving_new() {
    // `post.people = [person]` on a new post, then `save`: `Graph::through` writes the post, the
    // person and the join row with both keys in one save (D209).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The recorder had already handed out a person id beyond the fixtures.
    loco_orm_conformance::ar::au::seed_next_id(&tx, "people", 5).await;
    let post = Graph::create(
        f1::Post::new()
            .set(f1::Post::title, "Hello")
            .set(f1::Post::body, "world"),
    )
    .through(
        f1::Post::people,
        f1::Person::new().set(f1::Person::first_name, "Sean"),
    )
    .save()
    .on(&tx)
    .await
    .expect("ok");
    check("L411", &post.id);
    let person = f1::Person::query()
        .filter(f1::Person::first_name.eq("Sean"))
        .order(f1::Person::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L412", &person.id);
    let reader = post
        .related(f1::Post::readers)
        .order(f1::Reader::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L413", &reader.post_id);
    check("L414", &reader.person_id);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_association_callback_ordering() {
    // `post.people_with_callbacks << person` is `assoc(..).push`; a new record is `create` (which
    // fires `before_add` on the new values, `after_add` on the saved row) or `build_added` (D460).
    // Rails gives `push` and `=` several people at once, new ones among them; here a new person is created
    // on its own, and the built one is taken out by hand. The order of the callbacks is the same.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    f1::reset_pwc_log();
    let post = thinking(&tx).await;
    let rel = || post.assoc(f1::Post::people_with_callbacks);
    let last = |n: usize| -> Vec<(
        loco_orm_conformance::mig::Sym,
        loco_orm_conformance::mig::Sym,
        String,
    )> {
        let log = f1::pwc_log();
        log[log.len() - n..]
            .iter()
            .map(|(a, b, c)| {
                (
                    loco_orm_conformance::mig::Sym::new(a),
                    loco_orm_conformance::mig::Sym::new(b),
                    c.clone(),
                )
            })
            .collect()
    };
    let person = |name: &str| f1::Person::new().set(f1::Person::first_name, name);

    let michael = f1::Person::find(1).on(&tx).await.unwrap();
    rel().push(&michael).on(&tx).await.unwrap();
    check("L834", &last(2));

    let david = f1::Person::find(2).on(&tx).await.unwrap();
    let bob = person("Bob").create().on(&tx).await.unwrap();
    let two = [david.clone(), bob];
    rel().push_all(&two).on(&tx).await.unwrap();
    rel().create(person("Lary")).on(&tx).await.unwrap();
    check("L840", &last(6));

    let ted = rel().build_added(person("Ted")).unwrap();
    check("L850", &last(2));

    rel().create(person("Sam")).on(&tx).await.unwrap();
    check("L856", &last(2));

    let julian = person("Julian").create().on(&tx).await.unwrap();
    let roger = person("Roger").create().on(&tx).await.unwrap();
    // the unsaved `Ted` is in Rails' in-memory target, so `=` removes it too
    rel().discard_built(&ted).unwrap();
    rel()
        .replace(&[michael, david, julian, roger])
        .on(&tx)
        .await
        .unwrap();
    let log = f1::pwc_log();
    let mut removed: Vec<String> = log[log.len() - 12..log.len() - 4]
        .iter()
        .map(|e| e.2.clone())
        .collect();
    removed.sort();
    check("L862", &removed);
    check("L863", &last(4));

    let _ = rel().build_added(person("Ted")).unwrap();
    check("L871", &last(2));

    rel().create(person("Sam")).on(&tx).await.unwrap();
    check("L877", &last(2));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_readonly_should_be_false(
) {
    // `readonly?` is the row's type: a through association is a plain `Post` unless the relation
    // is declared `readonly` (which loads `Readonly<Post>`), so both reads answer `false`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = f1::Person::find(1).on(&tx).await.unwrap();
    let first = michael
        .related(f1::Person::posts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("michael has a post");
    check("L1103", &!first.readonly_p());
    let all = michael
        .related(f1::Person::posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1104", &!all[0].readonly_p());
}

/// `people.collect(&:first_name)` of a collection in memory: its stored rows, then the ones built on it.
fn target_names<R>(people: &loco_orm::write::Collection<R>) -> Vec<String>
where
    R: loco_orm::Relation<Target = f1::Person>,
    R::Source: loco_orm::Keyed,
{
    people
        .target()
        .filter_map(|person| match person {
            loco_orm::write::TargetMember::Stored(row) => Some(row.first_name.clone()),
            loco_orm::write::TargetMember::Built(built) => built.get(f1::Person::first_name),
        })
        .collect()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_new_by_building() {
    // On the pool: the transaction of the save is one that Rails counts.
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();

    let (post, sql) = capture(f1::Post::find(2).on(db)).await;
    let post = post.unwrap();
    check("L350", &sql.statements.len());
    let (mut people, sql) = capture(async {
        let mut people = post.assoc(f1::Post::people).collection();
        people.build(f1::Person::new().set(f1::Person::first_name, "Bob"));
        people.build(f1::Person::new().set(f1::Person::first_name, "Ted"));
        people
    })
    .await;
    check("L352", &sql.statements.len());
    // Reading the names loads the association once and keeps the built people.
    let ((bob, ted), sql) = Box::pin(capture(async {
        people.load().on(db).await.unwrap();
        let bob = target_names(&people);
        people.load().on(db).await.unwrap();
        (bob, target_names(&people))
    }))
    .await;
    check("L358/0:assert_operator", &bob);
    check("L358/3:assert_operator", &ted);
    check("L358", &sql.statements.len());
    // `body += "-changed"; save`: the post, then each built person and its join row, in one transaction.
    let body = format!("{}-changed", post.body);
    let (saved, sql, control) = Box::pin(capture_counted(db.transaction(async |tx| {
        let post = post
            .change()
            .set(f1::Post::body, body)
            .update()
            .on(tx)
            .await?;
        people.save_built().on(tx).await?;
        Ok::<_, loco_orm::Error>(post)
    })))
    .await;
    saved.unwrap();
    check("L366", &(sql.statements.len() + control));
    check("L371", &people_names(&thinking(db).await, db).await);
    check("L372", &people_names(&thinking(db).await, db).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_save_with_has_many_inverse() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    // `person = post.people.build(first_name: "Bob")`, then `person.save`: the collection holds the new person,
    // and saving what it holds writes the person and its join row.
    let post = thinking(&tx).await;
    let mut held = post.assoc(f1::Post::people).collection();
    held.build(f1::Person::new().set(f1::Person::first_name, "Bob"));
    held.load().on(&tx).await.unwrap();
    held.save_built().on(&tx).await.unwrap();
    let person = held.last().unwrap().id;
    let post = post.reload().on(&tx).await.unwrap();
    let (people, sql) = capture(post.related(f1::Post::people).all().on(&tx)).await;
    check_relation_sql("L381", &sql);
    let ids: Vec<_> = people.unwrap().iter().map(|row| row.id).collect();
    check("L381/2:assert", &ids.contains(&person));
}

/// `Person`: `has_one :reader`.
#[model(table_name = "people")]
#[has_one(reader: HasOneReader, foreign_key = person_id)]
pub struct HasOnePerson {
    pub id: Id<HasOnePerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: chrono::NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: chrono::NaiveDateTime,
}

/// `Reader`, the join row of `posts` and `people`.
#[model(table_name = "readers")]
pub struct HasOneReader {
    pub id: Id<HasOneReader>,
    pub post_id: Id<f1::Post>,
    pub person_id: Id<HasOnePerson>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_save_with_has_one_inverse() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    // `person = post.single_people.build(first_name: "Bob")`, then `person.save`: the collection holds the new person,
    // and saving what it holds writes the person and its join row.
    let post = thinking(&tx).await;
    let mut held = post.assoc(f1::Post::single_people).collection();
    held.build(f1::Person::new().set(f1::Person::first_name, "Bob"));
    held.load().on(&tx).await.unwrap();
    held.save_built().on(&tx).await.unwrap();
    let person = held.last().unwrap().id;
    let post = post.reload().on(&tx).await.unwrap();
    let (people, sql) = capture(post.related(f1::Post::single_people).all().on(&tx)).await;
    check_relation_sql("L390", &sql);
    let ids: Vec<_> = people.unwrap().iter().map(|row| row.id).collect();
    check("L390/2:assert", &ids.contains(&person));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_remove_then_save() {
    // `post.people.build Bob; ted = build Ted; post.people.delete(ted); post.save!`: Ted is
    // attached to the graph and taken back (`Graph::detach`) before the save.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = thinking(&tx).await;
    Graph::of(&post)
        .through(
            f1::Post::people,
            f1::Person::new().set(f1::Person::first_name, "Bob"),
        )
        .through(
            f1::Post::people,
            f1::Person::new().set(f1::Person::first_name, "Ted"),
        )
        .detach(
            f1::Post::people,
            f1::Person::new().set(f1::Person::first_name, "Ted"),
        )
        .save()
        .on(&tx)
        .await
        .expect("saved");
    check("L401", &people_names(&post, &tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_through_setter_raises_exception_when_invalid_ids_set(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t4::Author::find(1).on(&tx).await.unwrap();
    // `essay_category_ids = [general.name, "Unknown"]`: ids are the source's `primary_key: :name`.
    let set = david
        .assoc(t4::Author::essay_categories)
        .set_ids_by(
            t4::Category::name,
            ["General".to_owned(), "Unknown".to_owned()],
        )
        .on(&tx)
        .await;
    check_err("L1068", &set);
    check("L1070", &set.unwrap_err().to_string());
}

/// `author.named_categories.build(name: "Primary")`, `author.save` (`has_many :named_categories, through: :categorizations`, the
/// categorization's key to the category is its `name`, not its id): the category and the categorization row that names it are
/// written, and the reloaded collection holds the category (`has_many_through_associations_test.rb:994`, unit XI, D2808).
#[tokio::test]
async fn associations__has_many_through_associations__test_collection_build_with_nonstandard_primary_key_on_belongs_to(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = t4::Author::find(Id::new(loco_orm_conformance::fixtures::authors::MARY))
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&author)
        .through(
            t4::Author::named_categories,
            t4::Category::new().set(t4::Category::name, "Primary"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let exists = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(author.id))
        .filter(t4::Categorization::named_category_name.eq("Primary"))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check_held("L998", &["assert"], exists);
    let categories = author
        .related(t4::Author::named_categories)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let categories: Vec<_> = categories
        .iter()
        .map(loco_orm_conformance::ser::record)
        .collect();
    loco_orm_conformance::oracle::check_member("L999", &categories);
}

// ---- a through a join table with no primary key (unit XI, D2808) -------------------------------------------------

mod no_pk {
    use super::*;
    use loco_orm_conformance::ar::assoc::xi::{LessonStudent, XLesson, XStudent};

    async fn sicp_with_ben(tx: &Transaction<'_>) -> XLesson {
        Graph::create(XLesson::new().set(XLesson::name, "SICP"))
            .through(
                XLesson::students,
                XStudent::new().set(XStudent::name, "Ben Bitdiddle"),
            )
            .save()
            .on(tx)
            .await
            .unwrap()
    }

    /// `sicp.students << ben`, `sicp.save!` (`:167`).
    #[tokio::test]
    async fn associations__has_many_through_associations__test_no_pk_join_table_append() {
        let cx = Cx::new(&[]).await;
        let tx = cx.tx().await;
        let lesson = sicp_with_ben(&tx).await;
        let joined = lesson
            .related(XLesson::students)
            .count()
            .on(&tx)
            .await
            .unwrap();
        check_held("L173", &["assert"], joined == 1);
    }

    /// Two students, then `sicp.students.destroy(*student.all)`: both join rows go, the students stay (`:176`).
    #[tokio::test]
    async fn associations__has_many_through_associations__test_no_pk_join_table_delete() {
        let cx = Cx::new(&[]).await;
        let tx = cx.tx().await;
        let lesson = Graph::create(XLesson::new().set(XLesson::name, "SICP"))
            .through(
                XLesson::students,
                XStudent::new().set(XStudent::name, "Ben Bitdiddle"),
            )
            .through(
                XLesson::students,
                XStudent::new().set(XStudent::name, "Louis Reasoner"),
            )
            .save()
            .on(&tx)
            .await
            .unwrap();
        let students = XStudent::query().all().on(&tx).await.unwrap();
        let join_before = LessonStudent::query().count().on(&tx).await.unwrap();
        let students_before = XStudent::query().count().on(&tx).await.unwrap();
        check_held("L184", &["assert"], lesson.id.get() > &0);
        check("L187", &join_before);
        let mut removed = 0;
        for s in &students {
            removed += lesson
                .assoc(XLesson::students)
                .destroy(s)
                .on(&tx)
                .await
                .unwrap();
        }
        let join_after = LessonStudent::query().count().on(&tx).await.unwrap();
        let students_after = XStudent::query().count().on(&tx).await.unwrap();
        let both_removed = removed >= 2 && join_after + 2 <= join_before;
        check(
            "L188",
            &both_removed.then_some(students_after - students_before),
        );
    }

    /// The join model's `after_destroy` runs when a student is removed (`:195`).
    #[tokio::test]
    async fn associations__has_many_through_associations__test_no_pk_join_model_callbacks() {
        use loco_orm_conformance::ar::assoc::xi::LESSON_STUDENT_DESTROYED;
        use std::sync::atomic::Ordering;
        let cx = Cx::new(&[]).await;
        let tx = cx.tx().await;
        let lesson = sicp_with_ben(&tx).await;
        check_held("L206", &["assert"], lesson.id.get() > &0);
        let before = LESSON_STUDENT_DESTROYED.load(Ordering::SeqCst);
        for s in XStudent::query().all().on(&tx).await.unwrap() {
            lesson
                .assoc(XLesson::students)
                .destroy(&s)
                .on(&tx)
                .await
                .unwrap();
        }
        check_held(
            "L210",
            &["assert"],
            LESSON_STUDENT_DESTROYED.load(Ordering::SeqCst) > before,
        );
    }
}

/// `Category.create(name: "Fishing", authors: [Author.first])` while every `Categorization` is invalid does not raise
/// (`has_many_through_associations_test.rb:1261`, unit XI, D2808): the save answers `Error::Validation`, the join record's
/// own rules are checked before anything is written.
#[tokio::test]
async fn associations__has_many_through_associations__test_create_should_not_raise_exception_when_join_record_has_errors(
) {
    use loco_orm_conformance::ar::assoc::xi::{XCat, XCznAuthor};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = XCznAuthor::query()
        .order(XCznAuthor::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let saved = Graph::create(XCat::new().set(XCat::name, "Fishing"))
        .through(XCat::authors, Graph::update(author.change()))
        .save()
        .on(&tx)
        .await;
    let stored = XCat::query()
        .filter(XCat::name.eq("Fishing"))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L1264",
        &["assert_nothing_raised"],
        matches!(saved, Err(Error::Validation(_))) && stored == 0,
    );
}
