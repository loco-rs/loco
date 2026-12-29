//! Rows of unit HB (D218) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{check_held, check_relation_sql, known_gap, Dialect};
use loco_orm_conformance::prelude::*;

/// `assert_no_queries { .. }` at `key`: reading what was loaded sends no statement.
async fn no_queries<T>(key: &str, read: impl FnOnce() -> T) -> T {
    let (value, sql) = capture(async { read() }).await;
    loco_orm_conformance::oracle::check_held(
        key,
        &["assert_no_queries"],
        sql.statements.is_empty(),
    );
    value
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_reload_association_on_model_with_query_constraints_when_foreign_key_changes(
) {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    use loco_orm_conformance::schema::s::ShardedBlog;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let blog = ShardedBlog::new().create().on(&tx).await.unwrap();
    let blog_id = i32::try_from(*blog.id.get()).unwrap();
    let blog_post = CkBlogPost::new()
        .set(CkBlogPost::blog_id, blog_id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = CkComment::new()
        .set(CkComment::blog_id, Some(blog_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let nothing = comment
        .related(CkComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    // The comment has no post yet.
    check_held("L434#0", &["assert_equal"], nothing.is_none());
    // `comment.blog_post_id = blog_post.id`: the association follows the foreign key.
    let comment = comment
        .change()
        .set(CkComment::blog_post_id, Some(blog_post.id))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let found = comment
        .related(CkComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L434#0", &found);
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_after_add_called_after_save() {
    use loco_orm_conformance::ar::assoc::cb::{take_log, CbDeveloper, CbProject};
    use loco_orm_conformance::ar::au::seed_next_id;
    use loco_orm_conformance::fixtures::projects;
    let cx = Cx::new(&["projects", "developers"]).await;
    let tx = cx.tx().await;
    // The recorder's `developers` sequence stood at 12 when the test ran.
    seed_next_id(&tx, "developers", 12).await;
    let ar = CbProject::query()
        .find(Id::new(projects::ACTIVE_RECORD))
        .on(&tx)
        .await
        .unwrap();
    check("L147", &take_log());
    // `ar.developers_with_callbacks << alice`: the callbacks fire, `after_add` on the saved row.
    let alice = CbDeveloper::new().set(CbDeveloper::name, "alice");
    ar.assoc(CbProject::developers_with_callbacks)
        .create(alice)
        .on(&tx)
        .await
        .unwrap();
    check("L150", &take_log().last().cloned());
    ar.assoc(CbProject::developers_with_callbacks)
        .create(CbDeveloper::new().set(CbDeveloper::name, "bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L153", &take_log().last().cloned());
    // `.build(name: "charlie")`: nothing is written, `after_add` sees a new record.
    let _ = ar
        .assoc(CbProject::developers_with_callbacks)
        .build_added(CbDeveloper::new().set(CbDeveloper::name, "charlie"))
        .unwrap();
    check("L156", &take_log().last().cloned());
}

const PRECONFIGURED_FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "categories",
    "categories_posts",
];

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_habtm() {
    use loco_orm_conformance::ar::inc::InAuthor;
    use loco_orm_conformance::fixtures::authors;
    let cx = Cx::new(PRECONFIGURED_FIXTURES).await;
    let tx = cx.tx().await;
    // `authors(:david).posts_with_categories`, `-> { includes(:categories) }`: the posts come
    // with their categories, and the reads inside `assert_no_queries` are on the loaded rows.
    let david = InAuthor::query()
        .find(Id::new(authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let posts = david
        .related(InAuthor::posts_with_categories)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let one = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    let sizes = no_queries("L1127", || [posts.len(), one.categories().len()]).await;
    check("L1127/0:assert_equal", &sizes[0]);
    check("L1127/2:assert_equal", &sizes[1]);
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_has_many_and_habtm() {
    use loco_orm_conformance::ar::inc::InAuthor;
    use loco_orm_conformance::fixtures::authors;
    let cx = Cx::new(PRECONFIGURED_FIXTURES).await;
    let tx = cx.tx().await;
    // `posts_with_comments_and_categories`, `-> { includes(:comments, :categories) }`.
    let david = InAuthor::query()
        .find(Id::new(authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let posts = david
        .related(InAuthor::posts_with_comments_and_categories)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let one = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    let sizes = no_queries("L1136", || {
        [posts.len(), one.comments().len(), one.categories().len()]
    })
    .await;
    check("L1136/0:assert_equal", &sizes[0]);
    check("L1136/2:assert_equal", &sizes[1]);
    check("L1136/4:assert_equal", &sizes[2]);
}

#[tokio::test]
async fn associations__eager__test_including_associations_with_extensions_and_an_instance_dependent_scope_is_supported(
) {
    // Rails L1555: `Author.includes(:posts_with_extension_and_instance)`, a scope that takes the owner,
    // `order(:title)`, and a block with `extension_method`.
    use loco_orm_conformance::ar::inc::{InAuthor, InPostByTitle, PostsExtension};
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    let authors = InAuthor::query()
        .includes(InAuthor::posts_with_extension_and_instance)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let posts = InPostByTitle::query()
        .order(InPostByTitle::title)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1557/0:assert", &!authors.is_empty());
    for author in &authors {
        author
            .related(InAuthor::posts_with_extension_and_instance)
            .extension_method();
        // `assert_predicate author.posts_with_extension_and_instance, :loaded?`: the accessor exists
        // only when preloaded; it holds every post of the author, by title.
        let own: Vec<_> = posts
            .iter()
            .filter(|post| post.author_id == Some(author.id))
            .map(|post| post.title.as_str())
            .collect();
        let loaded: Vec<_> = author
            .posts_with_extension_and_instance()
            .iter()
            .map(|post| post.title.as_str())
            .collect();
        check("L1559/0:assert", &(loaded == own));
        check("L1559/1:assert", &(loaded == own));
    }
}

#[tokio::test]
async fn associations__extension__test_extension_with_scopes() {
    use loco_orm_conformance::ar::assoc::hb::{CommentsQueryExtension, ExtPost};
    use loco_orm_conformance::fixtures::posts as post_fx;
    let cx = Cx::new(&[
        "projects",
        "developers",
        "developers_projects",
        "comments",
        "posts",
    ])
    .await;
    let tx = cx.tx().await;
    let welcome = ExtPost::find(post_fx::WELCOME).on(&tx).await.unwrap();
    let offset_newest = welcome
        .assoc(ExtPost::comments)
        .query()
        .offset(1)
        .find_most_recent(&tx)
        .await
        .unwrap();
    check("L37", &offset_newest);
    let scoped_newest = welcome
        .assoc(ExtPost::comments)
        .query()
        .not_again()
        .find_most_recent(&tx)
        .await
        .unwrap();
    check("L38", &scoped_newest);
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_error() {
    use loco_orm_conformance::ar::assoc::ag::AgRestrictedErrorOne as Firm;
    use loco_orm_conformance::ar::assoc::e3::EAccount;
    use loco_orm_conformance::ar::assoc::AsRails;
    let cx = Cx::new(&["accounts", "companies"]).await;
    let tx = cx.tx().await;
    let firm = Firm::new()
        .set(Firm::name, "restrict")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = firm
        .assoc(Firm::account)
        .create(EAccount::new().set(EAccount::credit_limit, 10))
        .on(&tx)
        .await
        .unwrap();
    check("L282", &Some(AsRails(&account)));
    let destroyed = firm.clone().destroy().on(&tx).await;
    let errors = destroyed
        .as_ref()
        .err()
        .and_then(Error::validation)
        .unwrap();
    check("L286/0:assert", &!errors.full_messages().is_empty());
    check("L287", &errors.full_messages().first());
    check(
        "L288",
        &Firm::query()
            .filter(Firm::name.eq("restrict"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L289",
        &firm.related(Firm::account).exists().on(&tx).await.unwrap(),
    );
}

/// The `join_model_test.rb` fixtures the two `set_polymorphic` tests read.
const SET_POLY_FIXTURES: &[&str] = &["posts", "authors", "author_addresses", "tags", "taggings"];

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_many() {
    use loco_orm_conformance::ar::assoc::ah::AhOptTagging;
    use loco_orm_conformance::ar::assoc::t3::SpecialPost;
    let cx = Cx::new(SET_POLY_FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = SpecialPost::find(Id::new(2)).on(&tx).await.unwrap();
    // `tags(:misc).taggings.create`: a row of the tag with no taggable yet.
    let tagging = AhOptTagging::new()
        .set(AhOptTagging::tag_id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `posts(:thinking).taggings << tagging`.
    let tagging = thinking
        .assoc(SpecialPost::opt_taggings)
        .push(&tagging)
        .on(&tx)
        .await
        .unwrap();
    check("L133", &tagging.ser()["attributes"]["taggable_type"]);
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_one() {
    use loco_orm_conformance::ar::assoc::ah::AhOptTagging;
    use loco_orm_conformance::ar::assoc::t3::SpecialPost;
    let cx = Cx::new(SET_POLY_FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = SpecialPost::find(Id::new(2)).on(&tx).await.unwrap();
    let tagging = AhOptTagging::new()
        .set(AhOptTagging::tag_id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `posts(:thinking).tagging = tagging`: `set_counted` also answers the held owner, whose
    // `tags_count` the new tagging's counter callback moved in memory (D577).
    let (tagging, held) = thinking
        .assoc(SpecialPost::opt_tagging)
        .set_counted(&tagging)
        .on(&tx)
        .await
        .unwrap();
    check("L140", &tagging.ser()["attributes"]["taggable_type"]);
    check("L141", &tagging.ser()["attributes"]["taggable_id"]);
    // `assert_equal posts(:thinking), tagging.taggable`: the stored tagging loads its target.
    let stored = AhOptTagging::query()
        .includes(AhOptTagging::taggable)
        .find(tagging.id)
        .on(&tx)
        .await
        .unwrap();
    // Rails' `taggable` is the held post, counted in memory: the loaded one has to be the same row.
    let loaded = stored.taggable().unwrap().ser();
    if loaded["attributes"]["id"] != held.ser()["attributes"]["id"] {
        panic!("the tagging loads {loaded}, not the held post");
    }
    check("L142", &held.ser());
}

#[tokio::test]
async fn associations__join_model__test_create_associate_when_adding_to_has_many_through() {
    use loco_orm_conformance::ar::assoc::f1::Vertex;
    use loco_orm_conformance::ar::assoc::j1::{Post, PostTagging, Tag};
    let cx = Cx::new(&[
        "posts",
        "authors",
        "author_addresses",
        "tags",
        "taggings",
        "vertices",
        "edges",
    ])
    .await;
    let tx = cx.tx().await;
    async fn tags_size(tx: &Transaction<'_>) -> i64 {
        let post = Post::find(2).on(tx).await.unwrap();
        post.related(Post::tags).count().on(tx).await.unwrap() as i64
    }
    // `detect { |t| t.class != Tag }`: a typed read answers only `Tag` and `Tagging` rows, so the
    // check is that no row of either collection is an unsaved or foreign one (a zero id).
    async fn wrong(tx: &Transaction<'_>) -> (Option<Id<Tag>>, Option<Id<PostTagging>>) {
        let post = Post::find(2).on(tx).await.unwrap();
        let tags = post.related(Post::tags).all().on(tx).await.unwrap();
        let taggings =
            crate::common::models_of(post.related(Post::taggings).all().on(tx).await.unwrap());
        (
            tags.iter().find(|t| *t.id.get() <= 0).map(|t| t.id),
            taggings.iter().find(|t| *t.id.get() <= 0).map(|t| t.id),
        )
    }
    let count = tags_size(&tx).await;
    let push = Tag::new()
        .set(Tag::name, "pushme")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = Post::find(2).on(&tx).await.unwrap();
    post.assoc(Post::tags).push(&push).on(&tx).await.unwrap();
    // `post.tags << push` answers the collection: its relation's statement is the value.
    let (_, sql) = capture(post.related(Post::tags).all().on(&tx)).await;
    check_relation_sql("L504", &sql);
    let (w_tag, w_tagging) = wrong(&tx).await;
    check("L505", &w_tag);
    check("L507", &w_tagging);
    check("L509", &tags_size(&tx).await);
    check("L510", &tags_size(&tx).await);
    if tags_size(&tx).await != count + 1 {
        panic!("`post.tags << push` did not add one tag to {count}");
    }

    let foo = post
        .assoc(Post::tags)
        .create(Tag::new().set(Tag::name, "foo"))
        .on(&tx)
        .await
        .unwrap();
    // `assert_kind_of Tag, foo`: the class of what `create!` answered.
    let record = loco_orm_conformance::ser::Ser::ser(&foo);
    check(
        "L512",
        &serde_json::json!({ "__class": record["__record"] }),
    );
    if foo.name.as_deref() != Some("foo") {
        panic!("`tags.create!` answered {foo:?}");
    }
    let (w_tag, w_tagging) = wrong(&tx).await;
    check("L513", &w_tag);
    check("L515", &w_tagging);
    check("L517", &tags_size(&tx).await);
    check("L518", &tags_size(&tx).await);

    // `concat(a, b)`
    let abc = Tag::new().set(Tag::name, "abc").create();
    let def = Tag::new().set(Tag::name, "def").create();
    let two = [abc.on(&tx).await.unwrap(), def.on(&tx).await.unwrap()];
    let linked = post.assoc(Post::tags).push_all(&two).on(&tx).await.unwrap();
    if linked.len() != 2 {
        panic!("{linked:?}");
    }
    let all = post
        .related(Post::tags)
        .order(Tag::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L520", &crate::common::relation("Tag", &Ok(all)));
    let (w_tag, w_tagging) = wrong(&tx).await;
    check("L521", &w_tag);
    check("L523", &w_tagging);
    check("L525", &tags_size(&tx).await);
    check("L526", &tags_size(&tx).await);

    // `vertex_1.sinks << vertex_5` (Rails raises if the wrong reflection name sets the Edge's
    // `belongs_to`): the value is the sinks relation's statement.
    let v1 = Vertex::find(1).on(&tx).await.unwrap();
    let v5 = Vertex::find(5).on(&tx).await.unwrap();
    v1.assoc(Vertex::sinks).push(&v5).on(&tx).await.unwrap();
    let (_, sql) = capture(v1.related(Vertex::sinks).all().on(&tx)).await;
    check_relation_sql("L529", &sql);
}

#[tokio::test]
async fn associations__join_model__test_adding_to_has_many_through_should_return_self() {
    use loco_orm_conformance::ar::assoc::j1::{Post, Tag};
    let cx = Cx::new(&["posts", "authors", "author_addresses", "tags", "taggings"]).await;
    let tx = cx.tx().await;
    let post = Post::find(2).on(&tx).await.unwrap();
    let general = Tag::find(1).on(&tx).await.unwrap();
    let tags = post.assoc(Post::tags).load().on(&tx).await.unwrap();
    // `push` answers the join row of the tag it added, not the collection: the collection is what was held and that tag.
    let joined = post.assoc(Post::tags).push(&general).on(&tx).await.unwrap();
    let mut all = tags.into_vec();
    all.push(Tag::find(joined.tag_id.unwrap()).on(&tx).await.unwrap());
    check("L555", &crate::common::relation("Tag", &Ok(all)));
}

#[tokio::test]
async fn associations__join_model__test_deleting_by_integer_id_from_has_many_through() {
    use loco_orm_conformance::ar::assoc::j1::{Post, Tag};
    let cx = Cx::new(&["posts", "authors", "author_addresses", "tags", "taggings"]).await;
    let tx = cx.tx().await;
    let post = Post::find(2).on(&tx).await.unwrap();
    let before = post.related(Post::tags).count().on(&tx).await.unwrap();
    // `post.tags.delete(1)`
    let removed = post
        .assoc(Post::tags)
        .delete_ids([Id::<Tag>::new(1)])
        .on(&tx)
        .await
        .unwrap();
    if removed != 1 {
        panic!("`tags.delete(1)` removed {removed} rows");
    }
    let after = post.related(Post::tags).count().on(&tx).await.unwrap();
    // `assert_difference "post.tags.count", -1`.
    check("L612", &(after as i64 - before as i64));
    check(
        "L616",
        &post.related(Post::tags).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_deleting_by_string_id_from_has_many_through() {
    use loco_orm_conformance::ar::assoc::j1::{Post, Tag};
    let cx = Cx::new(&["posts", "authors", "author_addresses", "tags", "taggings"]).await;
    let tx = cx.tx().await;
    let post = Post::find(2).on(&tx).await.unwrap();
    let before = post.related(Post::tags).count().on(&tx).await.unwrap();
    // `post.tags.delete("1")`: text becomes an id where it is read.
    let id = "1".parse::<Id<Tag>>().unwrap();
    let removed = post
        .assoc(Post::tags)
        .delete_ids([id])
        .on(&tx)
        .await
        .unwrap();
    check("L622/0:assert_equal", &removed);
    let after = post.related(Post::tags).count().on(&tx).await.unwrap();
    // `assert_difference "post.tags.count", -1`.
    check("L622", &(after as i64 - before as i64));
    check(
        "L626",
        &post.related(Post::tags).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn reflection__test_association_primary_key_uses_explicit_primary_key_option_as_first_priority(
) {
    use loco_orm::{RelColumn, RelationInfo};
    use loco_orm_conformance::ar::cr::ShComment;
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(ShComment::blog_post_by_id);
    check("L689", &info.association_primary_key.map(RelColumn::name));
}
