//! `associations/join_model_test.rb`.
//!
//! A polymorphic `has_many :through` over taggings is `owner.related(Model::rel)`, one statement
//! (D101/D107). Rails' collection writes (`<<`, `create`, `create_tagging`) are those
//! of the association proxy (`post.assoc(Post::taggings)`). `assert_no_queries` on an
//! eager-loaded accessor is `capture(accessor)` with zero statements (D107, D108); `size` and
//! `reload.size` are `related(..).count`. An `assert_includes` on an unloaded relation records
//! the relation's SQL, not rows, so those rows are `check_held` with `contains`.
//!
//! The polymorphic `dependent: :nullify` rows are in `associations_pl.rs` (D207). Not built, recorded
//! as gaps: a custom primary key on a relation (`relation-primary-key`),
//! a counter cache over a polymorphic belongs_to (`counter-cache-morph`), raw `joins`/`select`
//! strings (`raw-sql-fragment`, `partial-select`), `size` over a counter cache
//! (`collection-proxy`).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::ah::AhOptTagging;
use loco_orm_conformance::ar::assoc::f1::{Edge, Vertex};
use loco_orm_conformance::ar::assoc::j1::*;
use loco_orm_conformance::ar::assoc::t4::Author as T4Author;
use loco_orm_conformance::ar::assoc::xd::{XdPost, XdTag};
use loco_orm_conformance::ar::cr::CrPost;
use loco_orm_conformance::oracle::{
    check_held, check_holds, check_member, check_pair_equal, check_passes, check_relation_sql,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::record;

/// `fixtures :posts, :authors, :author_addresses, :categories, :categorizations, :comments,
/// :tags, :taggings, :author_favorites, :vertices, :items, :books, :edges`
/// (`join_model_test.rb:25`).
const FIXTURES: &[&str] = &[
    "posts",
    "authors",
    "author_addresses",
    "categories",
    "categorizations",
    "comments",
    "tags",
    "taggings",
    "ratings",
    "author_favorites",
    "vertices",
    "items",
    "books",
    "edges",
];

const WELCOME: i64 = 1;
const THINKING: i64 = 2;
const AUTHORLESS: i64 = 3;
const DAVID: i64 = 1;
const MARY: i64 = 2;
const GENERAL_TAG: i64 = 1;
const MISC_TAG: i64 = 2;
const GENERAL_CATEGORY: i64 = 1;
const DVD: i64 = 1;

/// Unrecorded in the oracle (Rails records the statement, not rows): fail the port directly.
#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites of the port pass the values by value; test code"
)]
fn same<T: PartialEq + std::fmt::Debug>(a: T, b: T) {
    if a != b {
        panic!("{a:?} != {b:?}");
    }
}

/// `refute_predicate collection, :loaded?`.
macro_rules! not_loaded {
    ($key:literal, $collection:expr) => {
        check($key, &!$collection.loaded())
    };
}

/// The column a created tagging holds in memory.
fn taggable_type<T: loco_orm::Model>(tagging: &T) -> serde_json::Value {
    record(tagging)["attributes"]["taggable_type"].clone()
}

/// `assert_no_queries { .. }` on a loaded accessor.
macro_rules! no_queries {
    ($key:literal, $e:expr) => {{
        let (v, sql) = capture(async { $e }).await;
        check($key, &sql.statements.len());
        v
    }};
}

const fn id<T: loco_orm::Model>(n: i64) -> Id<T> {
    Id::new(n)
}

/// `Post` and its `has_one :tagging`: a replaced tagging keeps no taggable, so the pair can be NULL.
#[model(table_name = "posts")]
#[has_one(tagging: ReleasedTagging, as = taggable)]
pub struct TaggingPost {
    pub id: Id<TaggingPost>,
}

#[model(table_name = "taggings")]
pub struct ReleasedTagging {
    pub id: Id<ReleasedTagging>,
    pub tag_id: Option<i64>,
    #[polymorphic(TaggingPost = "Post")]
    pub taggable: Option<ReleasedTaggingTaggable>,
}

// ---- has_many through categorizations -------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_has_many() {
    // `assert_includes relation, record` on an unloaded relation sends the two fixture reads, then
    // one `SELECT 1 AS one .. LIMIT` probe with the key bound: `contains` (Rails `include?`).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(capture(async {
        let david = Author::find(DAVID).on(&tx).await?;
        let general = Category::find(GENERAL_CATEGORY).on(&tx).await?;
        david
            .related(Author::categories)
            .contains(general.id)
            .on(&tx)
            .await
    }))
    .await;
    check_sql("L29", &sql);
    // The recorded category is among the rows, and `contains` says so.
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let rows = david.related(Author::categories).all().on(&tx).await;
    let rows = rows.unwrap();
    let rows: Vec<_> = rows.iter().map(|c| record::<Category>(c)).collect();
    check_member("L29#0", if found.unwrap() { &rows } else { &[] });
}

#[tokio::test]
async fn associations__join_model__test_has_many_distinct_through_join_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(MARY).on(&tx).await.unwrap();
    check(
        "L41",
        &mary
            .assoc(Author::categorized_posts)
            .collection()
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L42",
        &mary
            .assoc(Author::unique_categorized_posts)
            .collection()
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_distinct_through_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::find(MARY).on(&tx).await.unwrap();
    let posts = author.assoc(Author::unique_categorized_posts).collection();
    not_loaded!("L47", posts);
    let (n, sql) = capture(
        author
            .related(Author::unique_categorized_posts)
            .count()
            .on(&tx),
    )
    .await;
    check("L48", &sql.statements.len());
    check("L48/0:assert_equal", &n.unwrap());
    let (n, sql) = capture(
        author
            .related(Author::unique_categorized_posts)
            .select(count_distinct(Post::title))
            .one()
            .on(&tx),
    )
    .await;
    check("L49", &sql.statements.len());
    check("L49/0:assert_equal", &n.unwrap());
    let (n, sql) = capture(
        author
            .related(Author::unique_categorized_posts)
            .filter(Post::title.is_null())
            .select(count_distinct(Post::title))
            .one()
            .on(&tx),
    )
    .await;
    check("L50", &sql.statements.len());
    check("L50/0:assert_equal", &n.unwrap());
    not_loaded!("L51", posts);
}

#[tokio::test]
async fn associations__join_model__test_has_many_distinct_through_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(MARY).on(&tx).await.unwrap();
    check(
        "L55",
        &mary
            .related(Author::unique_categorized_posts)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
}

// ---- polymorphic has_many through taggings --------------------------------------------------

/// `tags.*, authors.id as author_id`: a tag and the extra selected column, read as its attribute.
#[loco_orm::projection(Tag)]
pub struct TagWithAuthor {
    pub id: Id<Tag>,
    pub name: Option<String>,
    pub taggings_count: Option<i32>,
    #[select(loco_orm::sql::raw_expr::<i64>("authors.id"))]
    pub author_id: Option<i64>,
}

impl Ser for TagWithAuthor {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({"__record": "Tag", "attributes": {
            "id": self.id.ser(),
            "name": self.name.ser(),
            "taggings_count": self.taggings_count.ser(),
            "author_id": self.author_id.ser(),
        }})
    }
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_custom_select_and_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    // `posts(:welcome).tags.add_joins_and_select`: `select("tags.*, authors.id as author_id")` and the
    // two raw left joins, `.to_a` (no LIMIT), then `.first`.
    let rows = welcome
        .related(Post::tags)
        .joins_sql(
            "left outer join posts on taggings.taggable_id = posts.id \
             left outer join authors on posts.author_id = authors.id",
        )
        .select_as::<TagWithAuthor>()
        .all()
        .on(&tx)
        .await
        .unwrap();
    let tag = rows.into_iter().next().unwrap();
    check("L92", &tag);
    // `assert_nothing_raised { tag.author_id }`
    check("L93", &tag.author_id);
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many_going_through_join_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = XdPost::find(WELCOME).on(&tx).await.unwrap();
    // Rails' source scope (`includes(:tagging)`) loads it; here the read names what it loads.
    let tag = welcome
        .related(XdPost::tags)
        .includes(XdTag::plain_tagging)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let tagging = no_queries!("L60", tag.plain_tagging().map(|t| t.tag_id));
    same(tagging, Some(Some(tag.id)));
    check("L59", &crate::common::model_of(tag));
}

#[tokio::test]
async fn associations__join_model__test_count_polymorphic_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    check(
        "L66",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L67",
        &welcome.related(Post::tags).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = XdPost::find(WELCOME).on(&tx).await.unwrap();
    // Rails' source scope (`includes(:tagging)`) loads it; here the read names what it loads.
    let tag = welcome
        .related(XdPost::tags)
        .includes(XdTag::plain_tagging)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let tagging = no_queries!("L72", tag.plain_tagging().map(|t| t.tag_id));
    same(tagging, Some(Some(tag.id)));
    check("L71", &crate::common::model_of(tag));
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_include_on_source_reflection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = XdPost::find(WELCOME).on(&tx).await.unwrap();
    // Rails' source scope (`includes(:tagging)`) loads it; here the read names what it loads.
    let tag = welcome
        .related(XdPost::funky_tags)
        .includes(XdTag::plain_tagging)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let tagging = no_queries!("L79", tag.plain_tagging().map(|t| t.tag_id));
    same(tagging, Some(Some(tag.id)));
    check("L78", &crate::common::model_of(tag));
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_include_on_source_reflection_with_find(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = XdPost::find(WELCOME).on(&tx).await.unwrap();
    // Rails' source scope (`includes(:tagging)`) loads it; here the read names what it loads.
    let tag = welcome
        .related(XdPost::funky_tags)
        .includes(XdTag::plain_tagging)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let tagging = no_queries!("L86", tag.plain_tagging().map(|t| t.tag_id));
    same(tagging, Some(Some(tag.id)));
    check("L85", &crate::common::model_of(tag));
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_custom_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `taggings(:welcome_general).super_tag`
    let tagging = PostTagging::find(1).on(&tx).await.unwrap();
    check(
        "L97",
        &tagging
            .related(PostTagging::super_tag)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    check(
        "L98",
        &welcome
            .related(Post::super_tags)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

// ---- creating through a polymorphic has_many ------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_create_polymorphic_has_many_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    let old_count = welcome
        .related(Post::taggings)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let tagging = welcome
        .assoc(Post::taggings)
        .create(PostTagging::new().set(PostTagging::tag_id, id::<Tag>(MISC_TAG)))
        .on(&tx)
        .await
        .unwrap();
    check("L159", &taggable_type(&tagging));
    check(
        "L160#0",
        &(welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap() as i64),
    );
    check("L160#0", &(old_count + 1));
}

#[tokio::test]
async fn associations__join_model__test_create_bang_polymorphic_with_has_many_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    let old_count = welcome
        .related(Post::taggings)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let tagging = welcome
        .assoc(Post::taggings)
        .create(PostTagging::new().set(PostTagging::tag_id, id::<Tag>(MISC_TAG)))
        .on(&tx)
        .await
        .unwrap();
    check("L166", &taggable_type(&tagging));
    check(
        "L167#0",
        &(welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap() as i64),
    );
    check("L167#0", &(old_count + 1));
}

#[tokio::test]
async fn associations__join_model__test_create_polymorphic_has_one_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = TaggingPost::find(WELCOME).on(&tx).await.unwrap();
    let old_count = Tagging::query().count().on(&tx).await.unwrap();
    let tagging = welcome
        .assoc(TaggingPost::tagging)
        .create(ReleasedTagging::new().set(ReleasedTagging::tag_id, MISC_TAG))
        .on(&tx)
        .await
        .unwrap();
    check("L173", &taggable_type(&tagging));
    check("L174#0", &Tagging::query().count().on(&tx).await.unwrap());
    check("L174#0", &(old_count + 1));
}

// ---- dependent on a polymorphic has_many / has_one ------------------------------------------

#[tokio::test]
async fn associations__join_model__test_delete_polymorphic_has_many_with_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    check(
        "L178",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let first = welcome
        .related(Post::taggings)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let stored = Tagging::find(first.id.into_inner()).on(&tx).await.unwrap();
    stored
        .change()
        .set(
            Tagging::taggable_type,
            "PostWithHasManyDeleteAll".to_string(),
        )
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let post = PostWithHasManyDeleteAll::find(WELCOME)
        .on(&tx)
        .await
        .unwrap();
    let old_count = Tagging::query().count().on(&tx).await.unwrap();
    check("L184#0", &(old_count - 1));
    post.destroy().on(&tx).await.unwrap();
    check("L184#0", &Tagging::query().count().on(&tx).await.unwrap());
    check(
        "L185",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_delete_polymorphic_has_many_with_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    check(
        "L189",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let first = welcome
        .related(Post::taggings)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let stored = Tagging::find(first.id.into_inner()).on(&tx).await.unwrap();
    stored
        .change()
        .set(Tagging::taggable_type, "PostWithHasManyDestroy".to_string())
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let post = PostWithHasManyDestroy::find(WELCOME).on(&tx).await.unwrap();
    let old_count = Tagging::query().count().on(&tx).await.unwrap();
    check("L195#0", &(old_count - 1));
    post.destroy().on(&tx).await.unwrap();
    check("L195#0", &Tagging::query().count().on(&tx).await.unwrap());
    check(
        "L196",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}
#[tokio::test]
async fn associations__join_model__test_delete_polymorphic_has_one_with_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    let tagging = welcome
        .related(Post::tagging)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L211", &tagging.clone().map(crate::common::model_of));
    let stored = Tagging::find(tagging.unwrap().id.into_inner())
        .on(&tx)
        .await
        .unwrap();
    stored
        .change()
        .set(Tagging::taggable_type, "PostWithHasOneDestroy".to_string())
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let post = PostWithHasOneDestroy::find(WELCOME).on(&tx).await.unwrap();
    post.destroy().on(&tx).await.unwrap();
    check("L217", &Tagging::query().count().on(&tx).await.unwrap());
    check(
        "L219",
        &welcome
            .related(Post::tagging)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(crate::common::model_of),
    );
}
#[tokio::test]
async fn associations__join_model__test_has_many_with_piggyback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `authors_with_select`: `select("authors.*, categorizations.post_id")`, a column of the join table.
    // A through relation's scope holds only the target, so the join is spelled out from `Author`.
    let rows = Author::query()
        .joins(Author::categorizations)
        .filter(Categorization::category_id.eq(Id::new(3)))
        .select((Author::id, Categorization::post_id))
        .order(Author::id)
        .limit(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L235",
        &rows
            .first()
            .and_then(|(_, post)| post.map(|id| id.to_string())),
    );
}

// ---- eager loading --------------------------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_include_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let with = Post::query()
        .includes(Post::authors)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L249#0", &posts.len());
    check("L249#0", &with.len());
    for (i, (post, loaded)) in posts.iter().zip(&with).enumerate() {
        let authors = post.related(Post::authors).all().on(&tx).await.unwrap();
        let len = no_queries!("L251", loaded.authors().len());
        check(&format!("L251#{}", 2 * i + 1), &authors.len());
        check(&format!("L251#{}", 2 * i + 1), &len);
    }
}

#[tokio::test]
async fn associations__join_model__test_include_polymorphic_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let with = Post::query()
        .includes(Post::tags)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L274", &with.len());
    same(posts.len(), with.len());
    for (post, loaded) in posts.iter().zip(&with) {
        let n = post.related(Post::tags).count().on(&tx).await.unwrap();
        let len = no_queries!("L276", loaded.tags().len());
        check("L276", &len);
        same(usize::try_from(n).unwrap(), len);
    }
}

#[tokio::test]
async fn associations__join_model__test_include_polymorphic_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let with = Post::query()
        .includes(Post::taggings)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L283", &with.len());
    same(posts.len(), with.len());
    for (post, loaded) in posts.iter().zip(&with) {
        let n = post.related(Post::taggings).count().on(&tx).await.unwrap();
        let len = no_queries!("L285", loaded.taggings().len());
        check("L285", &len);
        same(usize::try_from(n).unwrap(), len);
    }
}

#[tokio::test]
async fn associations__join_model__test_preload_polymorphic_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let with = Post::query()
        .includes(Post::tags)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L673", &with.len());
    same(posts.len(), with.len());
    for (post, loaded) in posts.iter().zip(&with) {
        let n = post.related(Post::tags).count().on(&tx).await.unwrap();
        let len = no_queries!("L675", loaded.tags().len());
        check("L675", &len);
        same(usize::try_from(n).unwrap(), len);
    }
}

#[tokio::test]
async fn associations__join_model__test_preload_polymorphic_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let with = Post::query()
        .includes(Post::taggings)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L700", &with.len());
    same(posts.len(), with.len());
    for (post, loaded) in posts.iter().zip(&with) {
        let n = post.related(Post::taggings).count().on(&tx).await.unwrap();
        let len = no_queries!("L702", loaded.taggings().len());
        check("L702", &len);
        same(usize::try_from(n).unwrap(), len);
    }
}

#[tokio::test]
async fn associations__join_model__test_has_many_find_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L302",
        &david
            .related(Author::categories)
            .filter(Category::name.eq("General"))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L303",
        &david
            .related(Author::categories)
            .filter(Category::name.eq("Technology"))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_has_many_find_all() {
    use loco_orm_conformance::ar::assoc::k1 as k;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(DAVID).on(&tx).await.unwrap();
    let all = david
        .related(k::Author::comments)
        .order(k::Comment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L393", &all.first());
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_has_many_find_all_with_custom_class() {
    use loco_orm_conformance::ar::assoc::k1 as k;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(DAVID).on(&tx).await.unwrap();
    let all = david
        .related(k::Author::funky_comments)
        .order(k::Comment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L397", &all.first());
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_has_many_find_first() {
    use loco_orm_conformance::ar::assoc::k1 as k;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L401",
        &david
            .related(k::Author::comments)
            .order(k::Comment::id)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_include_polymorphic_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .includes(Post::tagging)
        .find(WELCOME)
        .on(&tx)
        .await
        .unwrap();
    let tagging = no_queries!("L258", post.tagging().map(|t| record::<PostTagging>(t)));
    check("L258/0:assert_equal", &tagging);
}

#[tokio::test]
async fn associations__join_model__test_include_polymorphic_has_one_defined_in_abstract_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = Item::query()
        .includes(Item::tagging)
        .find(DVD)
        .on(&tx)
        .await
        .unwrap();
    let tagging = no_queries!("L266", item.tagging().map(|t| record::<ItemTagging>(t)));
    check("L266/0:assert_equal", &tagging);
}

// ---- finders through a join model -----------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_has_many_find_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L290",
        &david
            .related(Author::categories)
            .all()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_find_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L294",
        &david
            .related(Author::categories)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_with_hash_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L298",
        &david
            .related(Author::categories_like_general)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_going_through_join_model_with_custom_foreign_key()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = Post::find(THINKING).on(&tx).await.unwrap();
    check(
        "L312",
        &relation(
            "Author",
            &thinking.related(Post::authors).all().on(&tx).await,
        ),
    );
    let authorless = Post::find(AUTHORLESS).on(&tx).await.unwrap();
    check(
        "L313",
        &relation(
            "Author",
            &authorless.related(Post::authors).all().on(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_going_through_join_model_with_custom_primary_key()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CrPost::query()
        .filter(CrPost::title.eq("So I was thinking"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let authors = post
        .related(CrPost::authors_using_author_id)
        .all()
        .on(&tx)
        .await;
    check("L317", &relation("Author", &authors));
}

#[tokio::test]
async fn associations__join_model__test_has_many_going_through_polymorphic_join_model_with_custom_primary_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CrPost::query()
        .filter(CrPost::title.eq("eager loading with OR'd conditions"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let tags = post
        .related(CrPost::tags_using_author_id)
        .all()
        .on(&tx)
        .await;
    check("L321", &relation("Tag", &tags));
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_with_custom_primary_key_on_belongs_to_source(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CrPost::query()
        .filter(CrPost::title.eq("So I was thinking"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let authors = post
        .related(CrPost::author_using_custom_pk)
        .all()
        .on(&tx)
        .await;
    check("L325", &relation("Author", &authors));
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_with_custom_primary_key_on_has_many_source(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CrPost::query()
        .filter(CrPost::title.eq("So I was thinking"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let authors = post
        .related(CrPost::authors_using_custom_pk)
        .order(T4Author::id)
        .all()
        .on(&tx)
        .await;
    check("L329", &relation("Author", &authors));
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_join_model_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    check(
        "L352",
        &relation(
            "Tagging",
            &welcome
                .related(Post::invalid_taggings)
                .all()
                .on(&tx)
                .await
                .map(crate::common::models_of),
        ),
    );
    check(
        "L353",
        &relation(
            "Tag",
            &welcome.related(Post::invalid_tags).all().on(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_polymorphic_with_source_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = Tag::find(GENERAL_TAG).on(&tx).await.unwrap();
    check(
        "L372",
        &general
            .related(Tag::tagged_posts)
            .order(Post::id)
            .all()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_polymorphic_associations_merges_through_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = Tag::find(GENERAL_TAG).on(&tx).await.unwrap();
    check(
        "L378",
        &relation(
            "Post",
            &general
                .related(Tag::null_tagged_posts)
                .order(Post::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
    check(
        "L379",
        &relation(
            "Post",
            &general
                .related(Tag::tagged_posts)
                .order(Post::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__join_model__test_eager_has_many_polymorphic_with_source_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tag = Tag::query()
        .includes(Tag::tagged_posts)
        .find(GENERAL_TAG)
        .on(&tx)
        .await
        .unwrap();
    let posts = no_queries!("L385", tag.tagged_posts().to_vec());
    let mut posts = posts;
    posts.sort_by_key(|p| p.id);
    check("L385/0:assert_equal", &posts);
    let taggings = tag.related(Tag::taggings).all().on(&tx).await.unwrap();
    check("L389", &taggings.len());
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_has_many_find_by_id() {
    // `comments.label` is an integer enum: the comment is the `k1` model, whose `label` is the
    // column's integer, read back by name.
    use loco_orm_conformance::ar::assoc::k1 as k;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1).on(&tx).await.unwrap();
    check(
        "L410",
        &david
            .related(k::Author::comments)
            .find(2)
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_polymorphic_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    // `Tagging.find(1, 2).sort_by(&:id)`
    let mut expected = PostTagging::query()
        .find_many([1, 2])
        .on(&tx)
        .await
        .unwrap();
    expected.sort_by_key(|t| t.id);
    check("L414#0", &expected);
    check(
        "L414#0",
        &david
            .related(Author::taggings_2)
            .order(PostTagging::id)
            .all()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_polymorphic_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L418",
        &david
            .related(Author::taggings)
            .distinct()
            .order(PostTagging::id)
            .all()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_include_has_many_through_polymorphic_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .includes(Author::taggings)
        .find(DAVID)
        .on(&tx)
        .await
        .unwrap();
    let mut taggings = no_queries!("L424", author.taggings().to_vec());
    taggings.sort_by_key(|t| t.id);
    taggings.dedup_by_key(|t| t.id);
    check("L424/0:assert_equal", &taggings);
}

#[tokio::test]
async fn associations__join_model__test_eager_load_has_many_through_has_many_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .includes(Post::invalid_tags)
        .order(Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    no_queries!("L439", post.invalid_tags().len());
}

#[tokio::test]
async fn associations__join_model__test_eager_belongs_to_and_has_one_not_singularized() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Author::query()
        .includes(Author::author_address)
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let address = AuthorAddress::query()
        .includes(AuthorAddress::author)
        .order(AuthorAddress::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L445", &address.map(|a| AuthorAddress { id: a.id }));
}

// ---- self referential has_many through ------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_self_referential_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    check(
        "L452",
        &relation(
            "Author",
            &david.related(Author::favorite_authors).all().on(&tx).await,
        ),
    );
    let mary = Author::find(MARY).on(&tx).await.unwrap();
    check(
        "L453",
        &relation(
            "Author",
            &mary.related(Author::favorite_authors).all().on(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__join_model__test_add_to_self_referential_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let new_author = Author::new()
        .set(Author::name, "Bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    david
        .assoc(Author::author_favorites)
        .create(AuthorFavorite::new().set(AuthorFavorite::favorite_author_id, new_author.id))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L459",
        &david
            .related(Author::favorite_authors)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_uses_conditions_specified_on_the_has_many_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L464",
        &!author
            .related(Author::comments)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .is_empty(),
    );
    check(
        "L465",
        &author
            .related(Author::nonexistent_comments)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .is_empty(),
    );
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_uses_correct_attributes() {
    use loco_orm_conformance::ser::Ser;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = Post::find(THINKING).on(&tx).await.unwrap();
    let (tag, sql) = capture(
        thinking
            .related(Post::tags)
            .filter(Tag::name.eq("General"))
            .first()
            .on(&tx),
    )
    .await;
    let tag = tag.unwrap().unwrap();
    check("L469", &tag.ser()["attributes"]["tag_id"]);
    same(tag.id.into_inner(), GENERAL_TAG);
    // A `Tag` has no field for a stray column of the join row, so the statement has to show that
    // none is read.
    let sent = &sql.statements[0];
    let columns = sent.split(" FROM ").next().unwrap();
    if columns.contains("taggings\".") || columns.contains("tag_id") {
        panic!("reads a column of the join row: {sent}");
    }
}

// ---- join rows without a key, sizes ----------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_add_to_join_table_with_no_id() {
    // `vertices(:vertex_1).sinks << vertices(:vertex_5)`: a join row in a table without a key.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pushed, mut sql) = Box::pin(capture(async {
        let v1 = Vertex::find(1).on(&tx).await?;
        let v5 = Vertex::find(5).on(&tx).await?;
        v1.assoc(Vertex::sinks).push(&v5).on(&tx).await
    }))
    .await;
    check_holds("L533#0", pushed.is_ok());
    // The insert reads the two columns back, where Rails reads nothing; the rest is Rails' text.
    if let Some(at) = sql.statements[2].find(" RETURNING ") {
        sql.statements[2].truncate(at);
    }
    check_sql("L533", &sql);
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_collection_size_doesnt_load_target_if_not_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::find(DAVID).on(&tx).await.unwrap();
    let comments = author.assoc(Author::comments).collection();
    check("L538", &comments.size().on(&tx).await.unwrap());
    check("L539", &!comments.loaded());
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_sum_uses_calculations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let sum = david
        .related(Author::comments)
        .select(sum(Comment::post_id.raw()))
        .one()
        .on(&tx)
        .await
        .unwrap();
    check("L630", &sum);
}

#[tokio::test]
async fn associations__join_model__test_calculations_on_has_many_through_should_disambiguate_fields(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let max = david
        .related(Author::categories)
        .select(max(Category::id))
        .one()
        .on(&tx)
        .await
        .unwrap();
    check("L634", &max);
}

#[tokio::test]
async fn associations__join_model__test_distinct_has_many_through_should_retain_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    // `authors(:david).comments.map(&:id)`, sorted, and reversed.
    let comments = david.related(Author::comments).all().on(&tx).await.unwrap();
    let mut ids: Vec<_> = comments.iter().map(|c| c.id).collect();
    ids.sort();
    check("L647#0", &ids);
    ids.reverse();
    check("L648#0", &ids);
    check(
        "L647#0",
        &david
            .related(Author::ordered_uniq_comments)
            .ids()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L648#0",
        &david
            .related(Author::ordered_uniq_comments_desc)
            .ids()
            .on(&tx)
            .await
            .unwrap(),
    );
}

// ---- polymorphic eager loading --------------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .includes(Post::taggings)
        .find(WELCOME)
        .on(&tx)
        .await
        .unwrap();
    let expected = PostTagging::find(1).on(&tx).await.unwrap();
    let found = no_queries!("L654", post.taggings().iter().any(|t| **t == expected));
    check("L654/1:assert", &found);
    let members: Vec<_> = post
        .taggings()
        .iter()
        .map(|t| record::<PostTagging>(t))
        .collect();
    check_member("L655#0", &members);
    // `assert_includes posts(:welcome).taggings, taggings(:welcome_general)`, not loaded.
    let found = post
        .assoc(Post::taggings)
        .contains(&expected)
        .on(&tx)
        .await
        .unwrap();
    check_held("L655#0", &["assert_includes"], found);
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tagging = PostTagging::query()
        .includes(PostTagging::taggable)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let taggable = no_queries!("L662", tagging.taggable());
    check("L662/0:assert_equal", &{
        let PostTaggableRecord::Post(post) = taggable;
        post.clone()
    });
}

#[tokio::test]
async fn associations__join_model__test_polymorphic_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .includes(Post::taggings.includes(PostTagging::taggable))
        .find(WELCOME)
        .on(&tx)
        .await
        .unwrap();
    let taggable = no_queries!(
        "L667",
        post.taggings().first().map(
            loco_orm_conformance::ar::assoc::j1::LoadedPostTagging::taggable::<
                loco_orm::__private::Here,
                _,
            >
        )
    );
    check(
        "L667/0:assert_equal",
        &taggable.map(|PostTaggableRecord::Post(post)| post.clone()),
    );
}

// `Tagging.all.merge!(includes: :taggable, where: ["taggable_type != ?", "FakeModel"])`: the
// preload reads one statement per target class (posts, items, ratings); the filter is the three
// classes the fixtures tag. `assert_includes taggables, items(:dvd)` records the whole
// (STI-typed) list, so only the statement count of the accessor reads (L681) is checked (D841).
#[tokio::test]
async fn associations__join_model__test_preload_polymorph_many_types() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let taggings = AnyTagging::query()
        .includes(AnyTagging::taggable)
        .filter(Cond::any_of([
            AnyTagging::taggable.is_a::<Post>(),
            AnyTagging::taggable.is_a::<Item>(),
            AnyTagging::taggable.is_a::<JRating>(),
        ]))
        .order(AnyTagging::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    no_queries!("L681", {
        let _ = taggings[0].taggable();
        let _ = taggings[1].taggable();
    });
    // `assert_includes taggables, items(:dvd)` / `posts(:welcome)`
    let dvd = Item::find(DVD).on(&tx).await.unwrap();
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    let mut taggables = taggings.iter().map(|t| t.taggable());
    let item = taggables.find_map(|t| match t {
        AnyTaggableRecord::Item(i) if *i == dvd => Some(record::<Item>(i)),
        _ => None,
    });
    check_member("L687", item.as_slice());
    let mut taggables = taggings.iter().map(|t| t.taggable());
    let post = taggables.find_map(|t| match t {
        AnyTaggableRecord::Post(p) if *p == welcome => Some(record::<Post>(p)),
        _ => None,
    });
    check_member("L688", post.as_slice());
}

// `includes: :taggable, where: ["taggable_type IS NULL"]` raises nothing and returns the one
// fixture tagging with no target. `AnyTagging::taggable` is a required morph, so the NULL-typed
// row is read through the plain `Tagging` model (nothing to preload: there is no target).
#[tokio::test]
async fn associations__join_model__test_preload_nil_polymorphic_belongs_to() {
    // `includes: :taggable` over the rows with no type: nothing to load, and no error.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let loaded = AhOptTagging::query()
        .includes(AhOptTagging::taggable)
        .filter(loco_orm::raw::condition("taggable_type IS NULL"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    same(loaded.is_empty(), false);
    same(loaded.iter().all(|t| t.taggable().is_none()), true);
    check("L692", &crate::common::models_of(loaded));
}

// ---- include? on a has_many through ---------------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_has_many_through_include_uses_array_include_after_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let mut categories = david.assoc(Author::categories).collection();
    categories.load().on(&tx).await.unwrap();
    let category = david
        .related(Author::categories)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (loaded, found) = no_queries!(
        "L719",
        (categories.loaded(), categories.contains(&category))
    );
    // `assert_predicate david.categories, :loaded?` and `assert_includes` inside the block
    check("L719/0:assert", &loaded);
    check("L719/3:assert", &found);
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_include_checks_if_record_exists_if_target_not_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let category = david
        .related(Author::categories)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let david = david.reload().on(&tx).await.unwrap();
    let categories = david.assoc(Author::categories);
    let target = categories.collection();
    not_loaded!("L730", target);
    let (found, sql) = capture(categories.contains(&category).on(&tx)).await;
    check("L731", &sql.statements.len());
    check("L731/1:assert", &found.unwrap());
    not_loaded!("L734", target);
}

#[tokio::test]
async fn associations__join_model__test_has_many_through_include_returns_false_for_non_matching_record_to_verify_scoping(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let category = Category::new()
        .set(Category::name, "Not Associated")
        .create()
        .on(&tx)
        .await
        .unwrap();
    not_loaded!("L741", david.assoc(Author::categories).collection());
    check(
        "L742",
        &david
            .assoc(Author::categories)
            .contains(&category)
            .on(&tx)
            .await
            .unwrap(),
    );
}

// ---- table names that are not pluralized ----------------------------------------------------

#[tokio::test]
async fn associations__join_model__test_has_many_with_pluralize_table_names_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aircraft = Aircraft::new()
        .set(Aircraft::name, "Airbus 380")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let engine = Engine::new()
        .set(Engine::car_id, aircraft.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let engines = aircraft
        .related(Aircraft::engines)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L755#0", &engines);
    check_pair_equal("L755#0", &engines, &vec![engine]);
}

// ---- STI rows (unit T3, D126) --------------------------------------------------------------------
mod sti {
    use crate::common::relation;
    use loco_orm_conformance::ar::assoc::t3::{
        Author, Category, Post, SpecialPost, SubStiPost, Tag, Tagging, TaggingTaggable,
    };
    use loco_orm_conformance::fixtures::{authors, categories};
    use loco_orm_conformance::prelude::*;
    use loco_orm_conformance::ser::Ser;

    /// `join_model_test.rb:24`.
    const FIXTURES: &[&str] = &[
        "posts",
        "authors",
        "author_addresses",
        "categories",
        "categorizations",
        "comments",
        "tags",
        "taggings",
        "author_favorites",
        "vertices",
        "items",
        "books",
    ];

    /// `assert_includes authors(:mary).categories, categories(:sti_test)`: Rails records the
    /// unloaded relation's SQL text, which has no counterpart (GAPS-PP `relation-unloaded-sql`).
    #[tokio::test]
    async fn associations__join_model__test_has_many_inherited() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let mary = Author::find(Id::new(authors::MARY)).on(&tx).await.unwrap();
        let (found, sql) = capture(mary.related(Author::categories).all().on(&tx)).await;
        check_relation_sql("L33", &sql);
        let found = found.unwrap();
        if !found.iter().any(|c| c.id == Id::new(categories::STI_TEST)) {
            panic!("`mary.categories` lacks the sti_test category: {found:?}");
        }
    }

    #[tokio::test]
    async fn associations__join_model__test_inherited_has_many() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let sti_test = Category::find(Id::new(categories::STI_TEST))
            .on(&tx)
            .await
            .unwrap();
        let (authors_of, sql) = capture(sti_test.related(Category::authors).all().on(&tx)).await;
        check_relation_sql("L37", &sql);
        let authors_of = authors_of.unwrap();
        if !authors_of.iter().any(|a| a.id == Id::new(authors::MARY)) {
            panic!("`sti_test.authors` lacks mary: {authors_of:?}");
        }
    }

    /// `abstract_class` (`SubAbstractStiPost`) has no counterpart.
    /// `posts(:thinking).tags.first`: the tag through a post that is a `SpecialPost`.
    #[tokio::test]
    async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_inheritance(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let thinking = Post::find(Id::new(2)).on(&tx).await.unwrap();
        let tag = thinking.related(Post::tags).first().on(&tx).await.unwrap();
        check("L110", &tag);
    }

    #[tokio::test]
    async fn associations__join_model__test_polymorphic_has_many_going_through_join_model_with_inheritance_with_custom_class_name(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let thinking = Post::find(Id::new(2)).on(&tx).await.unwrap();
        let tag = thinking
            .related(Post::funky_tags)
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L114", &tag);
    }

    /// `tags(:misc).taggings.create(taggable: posts(:thinking))`: the tagging stores the base
    /// class, `Post`, for a `SpecialPost`.
    #[tokio::test]
    async fn associations__join_model__test_polymorphic_has_many_create_model_with_inheritance() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let thinking = Post::find(Id::new(2)).on(&tx).await.unwrap();
        // The class is the one the stored `type` column names.
        check(
            "L119",
            &serde_json::json!({ "__class": thinking.ser()["__record"] }),
        );
        let thinking = SpecialPost::find(Id::new(2)).on(&tx).await.unwrap();
        let misc = Tag::find(Id::new(2)).on(&tx).await.unwrap();
        let tagging = misc
            .assoc(Tag::taggings)
            .create(
                Tagging::new().set(Tagging::taggable, TaggingTaggable::SpecialPost(thinking.id)),
            )
            .on(&tx)
            .await
            .unwrap();
        let tagging = Tagging::find(tagging.id).on(&tx).await.unwrap();
        check("L122", &tagging.ser()["attributes"]["taggable_type"]);
    }

    #[tokio::test]
    async fn associations__join_model__test_polymorphic_has_one_create_model_with_inheritance() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let thinking = SpecialPost::find(Id::new(2)).on(&tx).await.unwrap();
        let misc = Tag::find(Id::new(2)).on(&tx).await.unwrap();
        // `tags(:misc).create_tagging(taggable: posts(:thinking))`
        let tagging = misc
            .assoc(Tag::tagging)
            .create(
                Tagging::new().set(Tagging::taggable, TaggingTaggable::SpecialPost(thinking.id)),
            )
            .on(&tx)
            .await
            .unwrap();
        let tagging = Tagging::find(tagging.id).on(&tx).await.unwrap();
        check("L127", &tagging.ser()["attributes"]["taggable_type"]);
    }

    /// `authors(:david).special_post_comments`.
    #[tokio::test]
    async fn associations__join_model__test_has_many_through_has_many_with_sti() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = Author::find(Id::new(1)).on(&tx).await.unwrap();
        let rows = david
            .related(Author::special_post_comments)
            .all()
            .on(&tx)
            .await;
        check("L642", &relation("Comment", &rows));
    }

    /// `authors(:david).sti_post_comments`: the comments of every `StiPost` descendant.
    #[tokio::test]
    async fn associations__join_model__test_has_many_through_goes_through_all_sti_classes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let sub = SubStiPost::new()
            .set(SubStiPost::title, "test")
            .set(SubStiPost::body, "test")
            .set(SubStiPost::author_id, Id::new(1))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let comment = loco_orm_conformance::ar::assoc::t3::Comment::new()
            .set(
                loco_orm_conformance::ar::assoc::t3::Comment::post_id,
                Id::new(sub.id.into_inner()),
            )
            .set(loco_orm_conformance::ar::assoc::t3::Comment::body, "test")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let _ = comment;
        let david = Author::find(Id::new(1)).on(&tx).await.unwrap();
        let mut ids: Vec<i64> = david
            .related(Author::sti_post_comments)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .iter()
            .map(|c| c.id.into_inner())
            .collect();
        ids.sort_unstable();
        check("L749", &ids);
    }

    /// `tags(:misc).taggings.create(taggable: SubAbstractStiPost)`: the abstract base class
    /// stores its own name.
    #[tokio::test]
    async fn associations__join_model__test_polymorphic_has_many_create_model_with_inheritance_and_custom_base_class(
    ) {
        use loco_orm_conformance::ar::assoc::t3::SubAbstractStiPost;
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = SubAbstractStiPost::new()
            .set(SubAbstractStiPost::title, "SubAbstractStiPost")
            .set(SubAbstractStiPost::body, "SubAbstractStiPost body")
            .create()
            .on(&tx)
            .await
            .unwrap();
        // The class is the one the stored `type` column names.
        let stored = Post::find(Id::new(post.id.into_inner()))
            .on(&tx)
            .await
            .unwrap();
        check(
            "L103",
            &serde_json::json!({ "__class": stored.ser()["__record"] }),
        );
        let misc = Tag::find(Id::new(2)).on(&tx).await.unwrap();
        let tagging = misc
            .assoc(Tag::taggings)
            .create(Tagging::new().set(
                Tagging::taggable,
                TaggingTaggable::SubAbstractStiPost(post.id),
            ))
            .on(&tx)
            .await
            .unwrap();
        let tagging = Tagging::find(tagging.id).on(&tx).await.unwrap();
        check("L106", &tagging.ser()["attributes"]["taggable_type"]);
    }
}

/// `authors_with_select` is `has_many :through` with `select("authors.*, categorizations.post_id")`: a record with a column of the join table (GAPS-PP `partial-select`).
#[tokio::test]
async fn associations__join_model__test_create_through_has_many_with_piggyback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let category = Category::find(3).on(&tx).await.unwrap();
    let ernie = category
        .assoc(Category::authors)
        .create(Author::new().set(Author::name, "Ernie"))
        .on(&tx)
        .await
        .unwrap();
    // Reading it back through the select that carries `categorizations.post_id`.
    let ids = Author::query()
        .joins(Author::categorizations)
        .filter(Categorization::category_id.eq(category.id))
        .select((Author::id, Categorization::post_id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let found = ids.iter().find(|(id, _)| *id == ernie.id);
    same(found.map(|(id, _)| *id), Some(ernie.id));
    check("L241", &found.is_some());
}

/// `Author.where(name = 'David').includes(:comments).order("comments.id").first`; the string
/// `where`/`order` are incidental (typed filter and order), the subject is the eager-loaded
/// has_many-through-has_many being readable without queries (D841).
#[tokio::test]
async fn associations__join_model__test_eager_load_has_many_through_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .filter(Author::name.eq("David"))
        .eager_load(Author::comments)
        .order(Comment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<_> = no_queries!(
        "L432",
        author
            .comments()
            .iter()
            .map(|c| c.id.into_inner())
            .collect::<Vec<_>>()
    );
    // `assert_equal [1, 2, ..], author.comments.collect(&:id)` inside the block
    check("L432/0:assert_equal", &ids);
}

#[tokio::test]
async fn associations__join_model__test_has_many_array_methods_called_by_method_missing() {
    // `categories.any? { .. }` / `.sort` reach Array through `method_missing`; the typed relation
    // loads explicitly (`all`) and the rows are an ordinary `Vec` (D1009, was `na(R02)`).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(DAVID).on(&tx).await.unwrap();
    let mut categories = david
        .related(Author::categories)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L307", &categories.iter().any(|c| c.name == "General"));
    categories.sort_by_key(|c| c.id);
    check("L308", &categories);
}

#[tokio::test]
async fn associations__join_model__test_associating_unsaved_records_with_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `saved_post.tags << new_tag`: the tag and its tagging are written by the one call.
    let saved_post = Post::find(THINKING).on(&tx).await.unwrap();
    let new_tag = saved_post
        .assoc(Post::tags)
        .create(Tag::new().set(Tag::name, "new"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L477",
        &Tag::query()
            .filter(Tag::id.eq(new_tag.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L478",
        &Post::query()
            .filter(Post::id.eq(saved_post.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let (found, sql) = capture(saved_post.related(Post::tags).contains(new_tag.id).on(&tx)).await;
    same(found.unwrap(), true);
    check_sql("L479", &sql);
    check(
        "L481",
        &Tag::query()
            .filter(Tag::id.eq(new_tag.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let tags = saved_post
        .related(Post::tags)
        .order(Tag::id)
        .all()
        .on(&tx)
        .await;
    check("L482", &relation("Tag", &tags));
    // `new_post.tags << saved_tag` on an unsaved post: nothing is written until the save.
    let general = Tag::find(1).on(&tx).await.unwrap();
    let new_post = Graph::create(
        Post::new()
            .set(Post::title, "Association replacement works!")
            .set(Post::body, "You best believe it."),
    )
    .through(Post::tags, Graph::of(&general));
    let stored = Post::query().filter(Post::title.eq("Association replacement works!"));
    check("L488", &!stored.clone().exists().on(&tx).await.unwrap());
    check(
        "L489",
        &Tag::query()
            .filter(Tag::id.eq(general.id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check_held(
        "L490",
        &["assert_includes"],
        new_post.includes(Post::tags, &general),
    );
    let new_post = new_post.save().on(&tx).await.unwrap();
    check("L493", &stored.exists().on(&tx).await.unwrap());
    let tags = new_post
        .related(Post::tags)
        .order(Tag::id)
        .all()
        .on(&tx)
        .await;
    check("L494", &relation("Tag", &tags));
    // `tags.build` / `tags.new`: a new record in the collection that no write stored.
    let stored = Tag::query().count().on(&tx).await.unwrap();
    let thinking = Post::find(THINKING).on(&tx).await.unwrap();
    let mut tags = thinking.assoc(Post::tags).collection();
    check("L496", &tags.build(Tag::new()).get(Tag::id).is_none());
    check("L497", &tags.build(Tag::new()).get(Tag::id).is_none());
    same(tags.built().len(), 2);
    same(Tag::query().count().on(&tx).await.unwrap(), stored);
}
