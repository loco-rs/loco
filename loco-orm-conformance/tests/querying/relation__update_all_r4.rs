//! `relation/update_all_test.rb` (unit R4, D175): grouped `update_all`, `update_all` over joins
//! written as Rails writes it (`UPDATE .. FROM`, a SET value may read a joined table).

use loco_orm_conformance::ar::assoc::r4::*;
use loco_orm_conformance::ar::assoc::t1::hmt::{Owner, Pet, Toy};
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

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
    let tag = R4Tag::query().order_by(R4Tag::id.asc()).first(&tx).await.unwrap().unwrap();
    // `scope :tagged_with, ->(id) { joins(:taggings).where(taggings: { tag_id: id }) }`.
    let tagged = || R4Post::query().join(R4Post::taggings).filter(R4Tagging::tag_id.eq(tag.id));
    tagged().change().title("rofl").update_all(&tx).await.unwrap();
    let posts = tagged().all(&tx).await.unwrap();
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
            .join(R4Post::comments)
            .group_by(R4Post::id)
            .having(count_of(R4Comment::id).ge(n))
    };
    most_commented(2).change().title("ig").update_all(&tx).await.unwrap();
    let ids = most_commented(2).select(R4Post::id).all(&tx).await.unwrap();
    check("L62", &n(ids.len() as u64));
    let mut commented = true;
    let mut renamed = true;
    for id in &ids {
        let comments = R4Comment::filter(R4Comment::post_id.eq(*id)).count(&tx).await.unwrap();
        commented &= comments >= 2;
        renamed &= R4Post::find(*id, &tx).await.unwrap().title == "ig";
    }
    check("L63", &commented);
    check("L64", &renamed);
    // `.having("count(comments.id) < 2").first`
    let ids = R4Post::query()
        .join(R4Post::comments)
        .group_by(R4Post::id)
        .having(count_of(R4Comment::id).lt(2))
        .select(R4Post::id)
        .all(&tx)
        .await
        .unwrap();
    let post = R4Post::find(ids[0], &tx).await.unwrap();
    check("L67", &post.title);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_group_by_and_having_without_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts = Vec::new();
    for (title, count) in [("low", 0), ("mid", 3), ("high", 9)] {
        let post = R4Post::new()
            .title(title)
            .body("x")
            .legacy_comments_count(count)
            .create(&tx)
            .await
            .unwrap();
        posts.push(post);
    }
    let relation = R4Post::filter(R4Post::id.in_list(posts.iter().map(|p| p.id)))
        .group_by(R4Post::id)
        .having(max(R4Post::legacy_comments_count).ge(3));
    let updated = relation.change().title("updated").update_all(&tx).await;
    check("L79", &updated.map(n));
    for (line, post) in [("L81", &posts[0]), ("L82", &posts[1]), ("L83", &posts[2])] {
        let reloaded = R4Post::find(post.id, &tx).await;
        check(line, &reloaded.map(|p| p.title));
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_order_and_limit_and_offset_updates_subset_only() {
    let cx = Cx::new(&["authors", "author_addresses", "comments", "companies", "developers", "owners", "posts"]).await;
    let tx = cx.tx().await;
    // `author.posts_sorted_by_id_limited.offset(1)`: `has_many :posts, -> { order("posts.id").limit(1) }`.
    let limited = || {
        R4Post::filter(R4Post::author_id.eq(Id::new(1)))
            .order_by(R4Post::id.asc())
            .limit(1)
            .offset(1)
    };
    check("L521", &limited().size(&tx).await.map(n));
    check("L522", &limited().limit(2).size(&tx).await.map(n));
    let updated = limited().change().body("bulk update!").update_all(&tx).await;
    check("L523", &updated.map(n));
    let thinking = R4Post::find(Id::new(2), &tx).await.unwrap();
    check("L524", &thinking.body);
    let welcome = R4Post::find(Id::new(1), &tx).await.unwrap();
    check("L525", &welcome.body);
}

#[tokio::test]
async fn relation__update_all__test_update_all_ignores_order_without_limit_from_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `author.posts_with_comments_and_categories`: posts joined to comments and categorizations, ordered.
    let posts = || {
        R4Post::filter(R4Post::author_id.eq(Id::new(1)))
            .join(R4Post::comments)
            .order_by(R4Post::id.asc())
    };
    let updated = posts().change().body("bulk update!").update_all(&tx).await;
    check("L484", &updated.is_ok());
}

// ---- SET values that read a joined table ---------------------------------------------------

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let toys = || Toy::query().join(Toy::pet).all_rows();
    check("L119", &toys().count(&tx).await);
    // `toys.update_all("name = pets.name")`.
    let updated = toys().change().name(joined::<Toy, _>(Pet::name)).update_all(&tx).await;
    check("L120", &updated.map(n));
    for toy in toys().order_by(Toy::toy_id.asc()).all(&tx).await.unwrap() {
        check("L123", &toy.name);
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_join_on_the_target_and_one_indirect_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Toy.joins(pet: [:owner])`.
    let toys = || Toy::query().join(Toy::pet).join(Pet::owner).all_rows();
    check("L145", &toys().count(&tx).await);
    let updated = toys().change().name(joined::<Toy, _>(Owner::name)).update_all(&tx).await;
    check("L146", &updated.map(n));
    for toy in toys().order_by(Toy::toy_id.asc()).all(&tx).await.unwrap() {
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
            .left_join(Pet::toys)
            .filter(Toy::name.eq("Bone") | Toy::name.is_null())
    };
    check("L193", &pets().exists(&tx).await);
    let count = pets().count(&tx).await.unwrap();
    // `name: Arel.sql("COALESCE(toys.name, 'Toyless')")`.
    let updated = pets()
        .change()
        .name(joined::<Pet, _>(coalesce(Toy::name, "Toyless")))
        .update_all(&tx)
        .await;
    check("L194", &updated.map(n));
    let missing = Pet::query().filter(!Pet::toys.exists()).first(&tx).await;
    check("L195", &missing.map(|p| p.and_then(|p| p.name)));
    let with_toys = Pet::query().join(Pet::toys).first(&tx).await;
    check("L196", &with_toys.map(|p| p.and_then(|p| p.name)));
    let _ = count;
}
