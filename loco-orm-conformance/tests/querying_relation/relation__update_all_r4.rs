//! `relation/update_all_test.rb` (unit R4, D175): grouped `update_all`, `update_all` over joins
//! written as Rails writes it (`UPDATE .. FROM`, a SET value may read a joined table).

use loco_orm_conformance::ar::assoc::r1::Author;
use loco_orm_conformance::ar::assoc::r4::*;
use loco_orm_conformance::ar::assoc::t1::hmt::{Owner, Pet, Toy};
use loco_orm_conformance::ar::assoc::t3;
use loco_orm_conformance::ar::cr::{CrOrder, CrOrderAgreement};
use loco_orm_conformance::ar::ht::HtAuthor;
use loco_orm_conformance::ar::inc::{InAuthor, InPostWithCommentsAndCategories};
use loco_orm_conformance::ar::{UpdateCallbackTopic, UPDATE_CALLBACK_TOPIC_COUNT};
use loco_orm_conformance::fixtures;
use loco_orm_conformance::oracle::{
    check_instants, check_match, Dialect as OracleDialect, Instants,
};
use loco_orm_conformance::prelude::*;
use std::sync::atomic::Ordering;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "comments",
    "companies",
    "developers",
    "owners",
    "posts",
    "people",
    "pets",
    "toys",
    "tags",
    "taggings",
    "treasures",
    "warehouse-things",
    "cpk_orders",
    "cpk_order_agreements",
];

fn n(v: impl TryInto<i64>) -> i64 {
    v.try_into().ok().unwrap()
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tag = R4Tag::query()
        .order(R4Tag::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `scope :tagged_with, ->(id) { joins(:taggings).where(taggings: { tag_id: id }) }`.
    let tagged = || {
        R4Post::query()
            .joins(R4Post::taggings)
            .filter(R4Tagging::tag_id.eq(tag.id))
    };
    tagged()
        .change()
        .set(R4Post::title, "rofl")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let posts = tagged().all().on(&tx).await.unwrap();
    check("L41", &n(posts.len() as u64));
    for post in &posts {
        check("L42", &post.title);
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_group_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `scope :most_commented, ->(n) { joins(:comments).group("posts.id").having("count(comments.id) >= ?", n) }`
    let most_commented = |n: i64| {
        R4Post::query()
            .joins(R4Post::comments)
            .group(R4Post::id)
            .having(count_of(R4Comment::id).ge(n))
    };
    most_commented(2)
        .change()
        .set(R4Post::title, "ig")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let ids = most_commented(2)
        .select(R4Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L62", &n(ids.len() as u64));
    let mut commented = true;
    let mut renamed = true;
    for id in &ids {
        let comments = R4Comment::filter(R4Comment::post_id.eq(*id))
            .count()
            .on(&tx)
            .await
            .unwrap();
        commented &= comments >= 2;
        renamed &= R4Post::find(*id).on(&tx).await.unwrap().title == "ig";
    }
    check("L63", &commented);
    check("L64", &renamed);
    // `.having("count(comments.id) < 2").first`
    let ids = R4Post::query()
        .joins(R4Post::comments)
        .group(R4Post::id)
        .having(count_of(R4Comment::id).lt(2))
        .select(R4Post::id)
        .order(R4Post::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = R4Post::find(ids[0]).on(&tx).await.unwrap();
    check("L67", &post.title);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_group_by_and_having_without_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts = Vec::new();
    for (title, count) in [("low", 0), ("mid", 3), ("high", 9)] {
        let post = R4Post::new()
            .set(R4Post::title, title)
            .set(R4Post::body, "x")
            .set(R4Post::legacy_comments_count, count)
            .create()
            .on(&tx)
            .await
            .unwrap();
        posts.push(post);
    }
    let relation = R4Post::filter(R4Post::id.in_list(posts.iter().map(|p| p.id)))
        .group(R4Post::id)
        .having(max(R4Post::legacy_comments_count).ge(3));
    let updated = relation
        .change()
        .set(R4Post::title, "updated")
        .update_all()
        .on(&tx)
        .await;
    check("L79", &updated.map(n));
    for (line, post) in [("L81", &posts[0]), ("L82", &posts[1]), ("L83", &posts[2])] {
        let reloaded = post.reload().on(&tx).await;
        check(line, &reloaded.map(|p| p.title));
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_order_and_limit_and_offset_updates_subset_only()
{
    let cx = Cx::new(&[
        "authors",
        "author_addresses",
        "comments",
        "companies",
        "developers",
        "owners",
        "posts",
    ])
    .await;
    let tx = cx.tx().await;
    // `author.posts_sorted_by_id_limited.offset(1)`: `has_many :posts, -> { order("posts.id").limit(1) }`.
    let author = HtAuthor::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let limited = || {
        author
            .related(HtAuthor::posts_sorted_by_id_limited)
            .offset(1)
    };
    check("L521", &limited().size().on(&tx).await.map(n));
    check("L522", &limited().limit(2).size().on(&tx).await.map(n));
    let updated = limited()
        .change()
        .set(t3::Post::body, "bulk update!")
        .update_all()
        .on(&tx)
        .await;
    check("L523", &updated.map(n));
    let thinking = R4Post::find(Id::new(2)).on(&tx).await.unwrap();
    check("L524", &thinking.body);
    let welcome = R4Post::find(Id::new(1)).on(&tx).await.unwrap();
    check("L525", &welcome.body);
}

#[tokio::test]
async fn relation__update_all__test_update_all_ignores_order_without_limit_from_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `-> { includes(:comments, :categories).order("posts.id") }`: the order has no limit beside it.
    let author = InAuthor::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let posts = || author.related(InAuthor::posts_with_comments_and_categories);
    let length = posts().all().on(&tx).await.map(|rows| rows.len());
    let updated = posts()
        .change()
        .set(InPostWithCommentsAndCategories::body, "bulk update!")
        .update_all()
        .on(&tx)
        .await;
    check("L484", &(length.is_ok() && updated.is_ok()));
    check("L484/0:assert_equal", &length);
    check("L484/0:assert_equal", &updated.map(n));
}

// ---- SET values that read a joined table ---------------------------------------------------

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let toys = || Toy::query().joins(Toy::pet).all_rows();
    check("L119", &toys().count().on(&tx).await);
    // `toys.update_all("name = pets.name")`.
    let updated = toys()
        .change()
        .set(Toy::name, joined::<Toy, _>(Pet::name))
        .update_all()
        .on(&tx)
        .await;
    check("L120", &updated.map(n));
    for toy in toys().order(Toy::toy_id.asc()).all().on(&tx).await.unwrap() {
        check("L123", &toy.name);
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_join_on_the_target_and_one_indirect_join(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Toy.joins(pet: [:owner])`.
    let toys = || Toy::query().joins(Toy::pet).joins(Pet::owner).all_rows();
    check("L145", &toys().count().on(&tx).await);
    let updated = toys()
        .change()
        .set(Toy::name, joined::<Toy, _>(Owner::name))
        .update_all()
        .on(&tx)
        .await;
    check("L146", &updated.map(n));
    for toy in toys().order(Toy::toy_id.asc()).all().on(&tx).await.unwrap() {
        check("L149", &toy.name);
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_outer_joins_can_reference_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Pet.left_outer_joins(:toys).where(toys: { name: ["Bone", nil] })`.
    let pets = || {
        Pet::query()
            .left_joins(Pet::toys)
            .filter(Toy::name.eq("Bone") | Toy::name.is_null())
    };
    check("L193", &pets().exists().on(&tx).await);
    // `name: Arel.sql("COALESCE(toys.name, 'Toyless')")`.
    let updated = pets()
        .change()
        .set(Pet::name, joined::<Pet, _>(coalesce(Toy::name, "Toyless")))
        .update_all()
        .on(&tx)
        .await;
    check("L194", &updated.map(n));
    let missing = Pet::query()
        .filter(!Pet::toys.exists())
        .first()
        .on(&tx)
        .await;
    check("L195", &missing.map(|p| p.and_then(|p| p.name)));
    let with_toys = Pet::query().joins(Pet::toys).first().on(&tx).await;
    check("L196", &with_toys.map(|p| p.and_then(|p| p.name)));
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_a_through_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pet = loco_orm_conformance::fixtures::pets::PARROT;
    let diamond = loco_orm_conformance::fixtures::treasures::DIAMOND;
    R4PetTreasure::new()
        .set(R4PetTreasure::pet_id, i32::try_from(pet).unwrap())
        .set(R4PetTreasure::treasure_id, Id::new(diamond))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `pet.treasures.left_joins(:ship)`: the pet's treasures through `pets_treasures`.
    let treasures = R4Treasure::query()
        .joins(R4Treasure::pet_treasures)
        .left_joins(R4Treasure::ship)
        .filter(R4PetTreasure::pet_id.eq(i32::try_from(pet).unwrap()));
    let updated = treasures
        .change()
        .set(R4Treasure::name, "Gold")
        .update_all()
        .on(&tx)
        .await;
    check("L133", &updated.map(n));
    let gold = R4Treasure::find(Id::new(diamond)).on(&tx).await;
    check("L134", &gold.map(|t| t.name));
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_two_joins_on_the_target() {
    use loco_orm_conformance::fixtures::{companies, developers};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_columns(firm_id:, mentor_id: Mentor.create!(name:).id)` on jamis, david and poor_jamis.
    for (developer, firm, mentor) in [
        (developers::JAMIS, companies::FIRST_FIRM, "John"),
        (developers::DAVID, companies::ANOTHER_FIRM, "Goliath"),
        (developers::POOR_JAMIS, companies::ANOTHER_FIRM, "Doe"),
    ] {
        let mentor = R4Mentor::new()
            .set(R4Mentor::name, mentor)
            .create()
            .on(&tx)
            .await
            .unwrap();
        R4Developer::filter(R4Developer::id.eq(Id::new(developer)))
            .change()
            .set(R4Developer::firm_id, Id::new(firm))
            .set(R4Developer::mentor_id, mentor.id)
            .update_all()
            .on(&tx)
            .await
            .unwrap();
    }
    let developers = || {
        R4Developer::query()
            .joins(R4Developer::firm)
            .joins(R4Developer::mentor)
            .all_rows()
    };
    check("L175", &developers().count().on(&tx).await);
    let updated = developers()
        .change()
        .set(R4Developer::name, joined::<R4Developer, _>(R4Mentor::name))
        .update_all()
        .on(&tx)
        .await;
    check("L176", &updated.map(n));
    // `developers.each` has no ORDER BY, so the engine decides the order: Rails read SQLite in id order
    // and PostgreSQL in heap order after the updates (a different order on each trace). The three
    // names are compared as a set: they are put in the order the recorded dialect gave them.
    let mut names: Vec<Option<String>> = developers()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|developer| developer.name)
        .collect();
    let recorded: [&str; 3] = match cx.dialect() {
        OracleDialect::Sqlite => ["Goliath", "John", "Doe"],
        OracleDialect::Postgres => ["John", "Goliath", "Doe"],
    };
    names.sort_by_key(|name| recorded.iter().position(|r| Some(*r) == name.as_deref()));
    for name in &names {
        check("L179", name);
    }
}

loco_orm::alias!(Parent = R4Comment as "parent");
loco_orm::alias!(Grandparent = R4Comment as "parents_comments");

#[tokio::test]
async fn relation__update_all__test_update_all_with_self_left_joins_can_reference_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.left_joins(parent: :parent).joins(:post).where(parent: { parent: nil}).where.not(parent: nil)`.
    let lvl2 = || {
        R4Comment::query()
            .left_join_alias::<Parent, _, _>(R4Comment::parent)
            .left_join_alias_from::<Parent, Grandparent, _, _>(R4Comment::parent)
            .joins(R4Comment::post)
            .filter(Grandparent::col(R4Comment::id).is_null())
            .filter(R4Comment::parent_id.is_not_null())
    };
    check("L212", &lvl2().exists().on(&tx).await);
    // `body: Arel.sql("COALESCE(parent.body, posts.title)")`.
    let body = joined::<R4Comment, _>(coalesce_of(Parent::col(R4Comment::body), R4Post::title));
    let updated = lvl2()
        .change()
        .set(R4Comment::body, body)
        .update_all()
        .on(&tx)
        .await;
    check("L213", &updated.map(n));
}

// ---- optimistic locking and the class-level forms ---------------------------------------------

use loco_orm_conformance::ar::Person;
use loco_orm_conformance::fixtures::people;

/// `travel 5.seconds { now = Time.now.utc }`: the clock stands at this instant.
fn travelled() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

fn ids() -> [Id<Person>; 3] {
    [people::MICHAEL, people::DAVID, people::SUSAN].map(Id::new)
}

/// What the three locking rows read after the write: `[now] * 3` and `expected` versions.
async fn locked_people(line: [&str; 2], now: loco_orm::Timestamp, tx: &loco_orm::Transaction<'_>) {
    let people = || Person::filter(Person::id.in_list(ids())).order(Person::id.asc());
    let stamps = people().select(Person::updated_at).all().on(tx).await;
    for stamp in stamps.unwrap() {
        let key = format!("{}#0", line[0]);
        check_instants(&key, Instants::Equal, now.naive_utc(), stamp);
    }
    let versions = people().select(Person::lock_version).all().on(tx).await;
    check(line[1], &versions);
}

#[tokio::test]
async fn relation__update_all__test_update_all_cares_about_optimistic_locking() {
    let now = travelled();
    let cx = Cx::at(&["people"], now).await;
    let tx = cx.tx().await;
    let david = Person::find(Id::new(people::DAVID)).on(&tx).await.unwrap();
    check_instants(
        "L386",
        Instants::NotEqual,
        now.naive_utc(),
        david.updated_at,
    );
    Person::filter(Person::id.in_list(ids()))
        .change()
        .set(Person::updated_at, now.naive_utc())
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    locked_people(["L393", "L394"], now, &tx).await;
    // `david.touch(time: now)` on a record loaded before the bulk write.
    check_err("L396", &david.touch_at(now).on(&tx).await);
}

#[tokio::test]
async fn relation__update_all__test_update_counters_cares_about_optimistic_locking() {
    let now = travelled();
    let cx = Cx::at(&["people"], now).await;
    let tx = cx.tx().await;
    let david = Person::find(Id::new(people::DAVID)).on(&tx).await.unwrap();
    check_instants(
        "L407",
        Instants::NotEqual,
        now.naive_utc(),
        david.updated_at,
    );
    // `people.update_counters(touch: { time: now })`.
    Person::counters(ids())
        .touch_at(now)
        .update()
        .on(&tx)
        .await
        .unwrap();
    locked_people(["L414", "L415"], now, &tx).await;
    check_err("L417", &david.touch_at(now).on(&tx).await);
}

#[tokio::test]
async fn relation__update_all__test_touch_all_cares_about_optimistic_locking() {
    let now = travelled();
    let cx = Cx::at(&["people"], now).await;
    let tx = cx.tx().await;
    let david = Person::find(Id::new(people::DAVID)).on(&tx).await.unwrap();
    check_instants(
        "L428",
        Instants::NotEqual,
        now.naive_utc(),
        david.updated_at,
    );
    Person::filter(Person::id.in_list(ids()))
        .change()
        .touch_all(Some(now))
        .on(&tx)
        .await
        .unwrap();
    locked_people(["L435", "L436"], now, &tx).await;
    check_err("L438", &david.touch_at(now).on(&tx).await);
}

#[tokio::test]
async fn relation__update_all__test_klass_level_update_all() {
    let now = travelled();
    let cx = Cx::at(&["people"], now).await;
    let tx = cx.tx().await;
    let before = Person::query()
        .order(Person::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    Person::query()
        .all_rows()
        .change()
        .set(Person::updated_at, now.naive_utc())
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let after = Person::query()
        .order(Person::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    for (person, before) in after.iter().zip(&before) {
        check_instants(
            "L449",
            Instants::NotEqual,
            now.naive_utc(),
            before.updated_at,
        );
        check_instants("L455", Instants::Equal, now.naive_utc(), person.updated_at);
    }
}

#[tokio::test]
async fn relation__update_all__test_klass_level_touch_all() {
    let now = travelled();
    let cx = Cx::at(&["people"], now).await;
    let tx = cx.tx().await;
    let before = Person::query()
        .order(Person::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    Person::query()
        .all_rows()
        .change()
        .touch_all(Some(now))
        .on(&tx)
        .await
        .unwrap();
    let after = Person::query()
        .order(Person::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    for (person, before) in after.iter().zip(&before) {
        check_instants(
            "L465",
            Instants::NotEqual,
            now.naive_utc(),
            before.updated_at,
        );
        check_instants("L471", Instants::Equal, now.naive_utc(), person.updated_at);
    }
}

/// `Author.order("id DESC").update_all("id = id + 1")`: a SET of the primary key, with the order
/// kept in the key subselect.
#[tokio::test]
async fn relation__update_all__test_update_all_doesnt_ignore_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_equal authors(:david).id + 1, authors(:mary).id`: the update below must collide.
    let mary = Author::find(Id::new(fixtures::authors::MARY))
        .on(&tx)
        .await
        .unwrap();
    check("L490", mary.id.get());
    // `Author.order("id DESC").update_all("id = id + 1")`. Rails' statement fails on a duplicate
    // key and the test asserts the statement it sent: an UPDATE over a subselect that keeps the
    // order. The statement text is not compared (the order and SET are written as typed
    // expressions, not as the string Rails gets), only its shape.
    let (_, sql) = capture(
        Author::query()
            .all_rows()
            .order(Author::id.desc())
            .change()
            .rekey_with(loco_orm::__private::arithmetic(
                Author::id,
                loco_orm::__private::Arith::Add,
                Id::<Author>::new(1),
            ))
            .update_all()
            .on(&tx),
    )
    .await;
    check_match(
        "L502",
        sql.only(),
        r"(?is)\AUPDATE .+ \(SELECT .* ORDER BY .* DESC\)\z",
    );
}

/// `Cpk::Order.joins(:order_agreements).where(order_agreements: {signature: ..}).update_all(status:
/// "shipped")`: the update joins back to the table by every key column.
#[tokio::test]
async fn relation__update_all__test_update_all_composite_model_with_join_subquery() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // The statement text is not compared: loco-orm's `update_all` also stamps `updated_at` and
    // groups the key ties in parentheses (Rails' asserted value is the count, one row).
    let updated = CrOrder::query()
        .joins(CrOrder::order_agreements)
        .filter(CrOrderAgreement::signature.eq("def321"))
        .change()
        .set(CrOrder::status, "shipped")
        .update_all()
        .on(&tx)
        .await;
    check("L479", &updated.map(n));
}

/// `Cpk::Order.left_joins(:order_agreements)`: a composite primary key.
#[tokio::test]
async fn relation__update_all__test_update_all_with_left_joins_composite_primary_key_can_reference_joined_table(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // `Cpk::Order.left_joins(:order_agreements).where(order_agreements: { order_id: nil })`: the
    // agreements name the order by its `id` alone.
    let orders = || {
        CrOrder::query()
            .left_joins(CrOrder::order_agreements)
            .filter(CrOrderAgreement::order_id.is_null())
    };
    check("L219", &orders().exists().on(&tx).await);
    let updated = orders()
        .change()
        .set(
            CrOrder::status,
            joined::<CrOrder, _>(coalesce(CrOrderAgreement::signature, "orphan")),
        )
        .update_all()
        .on(&tx)
        .await;
    check("L220", &updated.map(n));
    let orphans = CrOrder::query()
        .filter(CrOrder::status.eq("orphan"))
        .count()
        .on(&tx)
        .await;
    check("L221", &orphans);
}

async fn topic_by(tx: &Transaction<'_>, id: Id<UpdateCallbackTopic>) -> UpdateCallbackTopic {
    UpdateCallbackTopic::find(id).on(tx).await.unwrap()
}

#[tokio::test]
async fn relation__update_all__test_update_on_relation() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let t1 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "arel")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t2 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "activerecord")
        .create()
        .on(&tx)
        .await
        .unwrap();
    UpdateCallbackTopic::query()
        .filter(UpdateCallbackTopic::id.in_list([t1.id, t2.id]))
        .update(|c| c.set(UpdateCallbackTopic::title, "adequaterecord"))
        .on(&tx)
        .await
        .unwrap();
    check("L329", &UPDATE_CALLBACK_TOPIC_COUNT.load(Ordering::SeqCst));
    check("L331", &topic_by(&tx, t1.id).await.title);
    check("L332", &topic_by(&tx, t2.id).await.title);
    check("L334", &topic_by(&tx, t1.id).await.author_name);
    check("L335", &topic_by(&tx, t2.id).await.author_name);
}

#[tokio::test]
async fn relation__update_all__test_update_with_ids_on_relation() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let t1 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "arel")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t2 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "activerecord")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Rails `none.update(ids, attrs)` updates through the class: `none` is not consulted.
    UpdateCallbackTopic::query()
        .none()
        .update_ids([t1.id, t2.id], |_, c| {
            c.set(UpdateCallbackTopic::title, "adequaterecord")
        })
        .on(&tx)
        .await
        .unwrap();
    check("L347", &UPDATE_CALLBACK_TOPIC_COUNT.load(Ordering::SeqCst));
    check("L349", &topic_by(&tx, t1.id).await.title);
    check("L350", &topic_by(&tx, t2.id).await.title);
    check("L352", &topic_by(&tx, t1.id).await.author_name);
    check("L353", &topic_by(&tx, t2.id).await.author_name);
}

#[tokio::test]
async fn relation__update_all__test_update_bang_on_relation() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let t1 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "arel")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t2 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "activerecord")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t3 = UpdateCallbackTopic::new()
        .set(UpdateCallbackTopic::title, "ar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    UpdateCallbackTopic::query()
        .filter(UpdateCallbackTopic::id.in_list([t1.id, t2.id]))
        .update(|c| c.set(UpdateCallbackTopic::title, "adequaterecord"))
        .on(&tx)
        .await
        .unwrap();
    check("L370", &UPDATE_CALLBACK_TOPIC_COUNT.load(Ordering::SeqCst));
    check("L372", &topic_by(&tx, t1.id).await.title);
    check("L373", &topic_by(&tx, t2.id).await.title);
    check("L374", &topic_by(&tx, t3.id).await.title);
    check("L376", &topic_by(&tx, t1.id).await.author_name);
    check("L377", &topic_by(&tx, t2.id).await.author_name);
    check("L378", &topic_by(&tx, t3.id).await.author_name);
}

/// `Cpk::Order.left_joins(:order_agreements).where(order_agreements: { order_id: nil })` (unit
/// XP, D3508): the joined update names `cpk_orders` twice, so a bare `"status"` is ambiguous.
macro_rules! orphan_orders {
    () => {
        CrOrder::query()
            .left_joins(CrOrder::order_agreements)
            .filter(CrOrderAgreement::order_id.is_null())
    };
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_joins_unqualified_set_reference_is_ambiguous(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // `update_all(status: Arel.sql("CONCAT(\"status\", 'orphan')"))`
    let updated = orphan_orders!()
        .change()
        .set(
            CrOrder::status,
            joined::<CrOrder, _>(loco_orm::sql::raw_expr::<String>(
                "CONCAT(\"status\", 'orphan')",
            )),
        )
        .update_all()
        .on(&tx)
        .await;
    check_err("L229#0", &updated);
    // `assert_raises(.., match: /ambiguous/)`
    let message = updated.err().map(|e| e.to_string()).unwrap_or_default();
    loco_orm_conformance::oracle::check_held(
        "L229#0",
        &["assert_raises"],
        message.contains("ambiguous"),
    );
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_joins_unqualified_where_reference_is_ambiguous(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // `where(Arel.sql("\"status\" != '123'")).update_all(status: "123")`
    let updated = orphan_orders!()
        .filter(loco_orm::raw::condition("\"status\" != '123'"))
        .change()
        .set(CrOrder::status, "123")
        .update_all()
        .on(&tx)
        .await;
    check_err("L237#0", &updated);
    // `assert_raises(.., match: /ambiguous/)`
    let message = updated.err().map(|e| e.to_string()).unwrap_or_default();
    loco_orm_conformance::oracle::check_held(
        "L237#0",
        &["assert_raises"],
        message.contains("ambiguous"),
    );
}
