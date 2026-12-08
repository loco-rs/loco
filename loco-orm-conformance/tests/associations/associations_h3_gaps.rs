//! Unit H3 (D166): the deferred rows of `has_many_associations_test`, `has_many_through_associations_test`
//! and `associations_test` that need a feature loco-orm does not have. Each stops on a `known_gap`
//! whose slug has a row in GAPS-PP.md; the KPIs count it as not passing.
use crate::common::{gap, relation};
use loco_orm_conformance::oracle::check_relation_sql;
use loco_orm_conformance::ar::au::{AuAuthor, AuCategorization, AuCategory, StrictCategory};
use loco_orm_conformance::ar::cr::{CrBook, CrOrder, CrOrderAgreement, ShBlogPost, ShComment};
use loco_orm_conformance::ar::assoc::nq::{NqAuthor, NqBook, NqPost};
use loco_orm_conformance::ar::ij;
use loco_orm_conformance::prelude::*;

const THROUGH_FIXTURES: &[&str] = &["authors", "categories", "categorizations"];

/// `Author.first`.
async fn first_author(tx: &Transaction<'_>) -> AuAuthor {
    AuAuthor::query()
        .order_by(AuAuthor::id)
        .first(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_should_not_raise_exception_when_join_record_has_errors(
) {
    // Rails asserts the unsaved record itself (`Category.create` answers the invalid draft, `c.categorizations.size` counts the unbuilt join records); a draft is not a record (D93), so only the save's outcome is expressible and that is another row.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_assign_array_to_new_record_builds_join_records(
) {
    // `Category.new(name:, authors: [Author.first])`: the graph holds the join record the
    // assignment builds; `Graph::attached` counts it before any save (D209).
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let graph = Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author));
    check("L1272", &graph.attached(StrictCategory::categorizations));
    // Saved over plain categorizations, the join row is persisted and reads back with both keys.
    // Asserted without an oracle key (D180): Rails' test stops at the in-memory size.
    let saved = Graph::create(AuCategory::new().name("Fishing"))
        .through(AuCategory::authors, Graph::of(&author))
        .save(&tx)
        .await
        .expect("saved");
    let joins = AuCategorization::query()
        .filter(AuCategorization::category_id.eq(saved.id))
        .all(&tx)
        .await
        .expect("joins");
    if joins.len() != 1 || joins[0].author_id != Some(author.id) {
        panic!("expected one join row for the author, found {} rows", joins.len());
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_bang_should_raise_exception_when_join_record_has_errors() {
    // `Category.create!(name:, authors: [Author.first])` with an always-invalid join record:
    // one `Graph` carries the category and its author, the join's own rules fail the save (D209).
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let created = Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author))
        .save(&tx)
        .await;
    check_err("L1278", &created);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_bang_should_raise_exception_when_join_record_has_errors() {
    // `c = Category.new(.., authors: [Author.first]); c.save!`.
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let graph = Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author));
    check_err("L1288", &graph.save(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_returns_falsy_when_join_record_has_errors() {
    // `assert_not c.save`: the failed save is `false`.
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let saved = match Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author))
        .save(&tx)
        .await
    {
        Ok(_) => true,
        Err(Error::Validation(_)) => false,
        Err(other) => panic!("unexpected: {other}"),
    };
    check("L1298", &saved);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_is_affected_by_unscoping()
{
    if gap("scoping") {
        return;
    }
    unreachable!("known gap: scoping");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_isnt_affected_by_scoping()
{
    if gap("scoping") {
        return;
    }
    unreachable!("known gap: scoping");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_single_has_many_through_association_with_unpersisted_parent_instance(
) {
    // a through read from a `Post.new` whose `author` was assigned in memory: a through query starts at a stored owner's key.
    if gap("through-unsaved-owner") {
        return;
    }
    unreachable!("known gap: through-unsaved-owner");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_nested_has_many_through_association_with_unpersisted_parent_instance(
) {
    // a through read from a `Post.new` whose `author` was assigned in memory: a through query starts at a stored owner's key.
    if gap("through-unsaved-owner") {
        return;
    }
    unreachable!("known gap: through-unsaved-owner");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks(
) {
    // the callback is on the join association (`has_many :pet_treasures, before_add:`) and reads `added.pet` of the join record a through `<<` builds; a through attach fires the through relation's callbacks, not the join relation's.
    if gap("association-callbacks-build") {
        return;
    }
    unreachable!("known gap: association-callbacks-build");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_circular_autosave_association_correctly_saves_multiple_records(
) {
    // one new `Seminar` shared by two built sections, saved once through a circular graph: a graph holds one shape per attachment.
    if gap("shared-new-target") {
        return;
    }
    unreachable!("known gap: shared-new-target");
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction(
) {
    // `part.mark_for_destruction` then `ship.parts[0].marked_for_destruction?`: Rails asserts the
    // flag survives loading the association target. `Destroy(part)` on a graph answers the mark
    // from its own wrapper (a constant), not from a load, so it cannot show survival; a mark on a
    // loaded row has no counterpart (D264: `Graph::targets` reads a graph being built only).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__test_loading_cpk_association_when_persisted_and_in_memory_differ() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new().shop_id(1).id(2).status("paid").create(&tx).await.unwrap();
    let book = order
        .assoc(CrOrder::books)
        .create(CrBook::new().author_id(Id::new(3)).id(4).title("Book"), &tx)
        .await
        .unwrap();
    // Another handle writes a different title; loading the collection does not touch `book`'s key.
    let other = CrBook::find((Id::new(3), 4), &tx).await.unwrap();
    other.change().title("A different title").update(&tx).await.unwrap();
    order.related(CrOrder::books).all(&tx).await.unwrap();
    check("L95", &vec![i64::from(*book.author_id.get()), i64::from(book.id)]);
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of() {
    if gap("inverse-of-identity") {
        return;
    }
    unreachable!("known gap: inverse-of-identity");
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_association_primary_key_sets_inverse_of(
) {
    if gap("inverse-of-identity") {
        return;
    }
    unreachable!("known gap: inverse-of-identity");
}

#[tokio::test]
async fn associations__test_belongs_to_association_does_not_use_parent_query_constraints_if_not_configured_to(
) {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = ShComment::find((969_142_904, 798_232_039), &tx).await.unwrap();
    // `comment.blog_post_by_id = BlogPost.new(blog_id: comment.blog_id, ..); comment.save`: the
    // association names `primary_key: :id`, so the new parent's `id` alone is the foreign key.
    Graph::of(&comment)
        .belongs_to(
            ShComment::blog_post_by_id,
            ShBlogPost::new().blog_id(comment.blog_id).title("Following best practices"),
        )
        .save(&tx)
        .await
        .unwrap();
    let persisted = ShBlogPost::query()
        .filter(ShBlogPost::title.eq("Following best practices"))
        .exists(&tx)
        .await;
    check("L299", &persisted);
    let comment = comment.reload(&tx).await.unwrap();
    let parent = comment.related(ShComment::blog_post_by_id).first(&tx).await.unwrap();
    check("L300", &parent);
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355), &tx).await.unwrap();
    // `Sharded::Comment.new(body:).save`: both constraint columns are NULL.
    let saved = CkComment::new().body("Great post! :clap:").create(&tx).await.unwrap();
    let comment = blog_post
        .assoc(CkBlogPost::comments)
        .push(&saved, &tx)
        .await
        .unwrap();
    let included = blog_post.assoc(CkBlogPost::comments).contains(&comment, &tx).await.unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::comments).all(&tx)).await;
    check_relation_sql("L324", &sql);
    check("L324/1:assert", &rows.map(|r| r.contains(&comment)));
    check("L324/2:assert", &included);
    check("L325", &comment.blog_post_id);
    check("L326", &comment.blog_id);
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_has_many_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355), &tx).await.unwrap();
    let (before, sql) = capture(blog_post.related(CkBlogPost::comments).all(&tx)).await;
    check_relation_sql("L333", &sql);
    check("L333/1:refute", &before.unwrap().is_empty());
    // `blog_post.comments = []`
    blog_post
        .assoc(CkBlogPost::comments)
        .replace(&[], &tx)
        .await
        .unwrap();
    let comment = CkComment::find(Id::new(798_232_039), &tx).await.unwrap();
    check("L337", &comment.blog_post_id);
    check("L338", &comment.blog_id);
    let after = blog_post.related(CkBlogPost::comments).all(&tx).await;
    check("L340", &relation("Sharded::Comment", &after));
    let blog_post = blog_post.reload(&tx).await.unwrap();
    let (again, sql) = capture(blog_post.related(CkBlogPost::comments).all(&tx)).await;
    check_relation_sql("L341", &sql);
    check("L341/1:assert", &again.unwrap().is_empty());
}

#[tokio::test]
async fn associations__test_assign_persisted_composite_foreign_key_belongs_to_association() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = ShComment::find((969_142_904, 798_232_039), &tx).await.unwrap();
    let another_blog = loco_orm_conformance::schema::s::ShardedBlog::find(Id::new(308_674_288), &tx)
        .await
        .unwrap();
    check("L347", &another_blog.id);
    // `Sharded::BlogPost.new(title:, blog_id:).save`: `id` is generated.
    let blog_post = ShBlogPost::new()
        .blog_id(308_674_288)
        .title("New post")
        .create(&tx)
        .await
        .unwrap();
    comment.assoc(ShComment::blog_post).set(&blog_post, &tx).await.unwrap();
    let comment = ShComment::find((308_674_288, 798_232_039), &tx).await.unwrap();
    let found = comment.related(ShComment::blog_post).first(&tx).await.unwrap();
    check("L353", &found);
    check("L354", &blog_post.blog_id);
    check("L355", &comment.blog_id);
    check("L356", &blog_post.id);
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_belongs_to_association() {
    use loco_orm_conformance::ar::assoc::ck::CkComment;
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = CkComment::find(Id::new(798_232_039), &tx).await.unwrap();
    let parent = comment.related(CkComment::blog_post).first(&tx).await.unwrap();
    check("L361", &parent);
    // `comment.blog_post = nil; comment.save`
    let comment = comment.assoc(CkComment::blog_post).clear(&tx).await.unwrap();
    check("L364", &comment.blog_id);
    check("L365", &comment.blog_post_id);
    let parent = comment.related(CkComment::blog_post).first(&tx).await.unwrap();
    check("L368", &parent);
    let comment = comment.reload(&tx).await.unwrap();
    let parent = comment.related(CkComment::blog_post).first(&tx).await.unwrap();
    check("L369", &parent);
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association() {
    // `comment.blog_post = BlogPost.new(..)` with no save: every value Rails asserts is the
    // in-memory target and the unsaved owner's attributes (the keys a save writes are ported in
    // `_with_autosave`).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__test_assign_belongs_to_cpk_model_by_id_attribute() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::find((979_687_674, 885_633_525), &tx).await.unwrap();
    // `agreement.order = order; agreement.save`: the agreement names the order by its `id` alone.
    let agreement = CrOrderAgreement::new()
        .order_id(Some(order.id))
        .signature("signed")
        .create(&tx)
        .await
        .unwrap();
    let agreement = agreement.reload(&tx).await.unwrap();
    let found = agreement.related(CrOrderAgreement::order).first(&tx).await.unwrap();
    check("L422", &found);
    check("L423", &agreement.order_id);
    check("L425", &found);
    check("L427", &agreement.order_id);
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association_with_autosave() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355), &tx).await.unwrap();
    // `blog_post.comments << Sharded::Comment.new(body:)`: an unsaved record is saved by the append.
    let comment: CkComment = blog_post
        .assoc(CkBlogPost::comments)
        .create(CkComment::new().body("Great post! :clap:"), &tx)
        .await
        .unwrap();
    let persisted = CkComment::query().filter(CkComment::id.eq(comment.id)).exists(&tx).await;
    check("L435", &persisted);
    let included = blog_post.assoc(CkBlogPost::comments).contains(&comment, &tx).await.unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::comments).all(&tx)).await;
    check_relation_sql("L436", &sql);
    check("L436/1:assert", &rows.map(|r| r.contains(&comment)));
    check("L436/2:assert", &included);
    check("L437", &comment.blog_post_id);
    check("L438", &comment.blog_id);
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association_with_autosave() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = CkComment::find(Id::new(798_232_039), &tx).await.unwrap();
    let another_blog = loco_orm_conformance::ar::kq::KqBlog::find(308_674_288, &tx).await.unwrap();
    check("L444", &another_blog.id);
    // `comment.blog_post = BlogPost.new(title:, blog_id: another_blog.id); comment.save`: the new parent
    // is saved first and the comment takes both halves of the link.
    Graph::of(&comment)
        .belongs_to(
            CkComment::blog_post,
            CkBlogPost::new().title("New post").blog_id(i32::try_from(another_blog.id).unwrap()),
        )
        .save(&tx)
        .await
        .unwrap();
    let comment = comment.reload(&tx).await.unwrap();
    let blog_post = comment.related(CkComment::blog_post).first(&tx).await.unwrap();
    check("L450", &blog_post.is_some());
    check("L451", &blog_post);
    check("L452", &blog_post.as_ref().map(|p| p.blog_id));
    check("L453", &comment.blog_id);
    check("L454", &comment.blog_post_id);
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkBlogPostTag, CkTag};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_tags", "sharded_blog_posts_tags"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355), &tx).await.unwrap();
    let tag = CkTag::new()
        .blog_id(blog_post.blog_id)
        .name("Ruby on Rails")
        .create(&tx)
        .await
        .unwrap();
    blog_post.assoc(CkBlogPost::tags).push(&tag, &tx).await.unwrap();
    let blog_post = blog_post.reload(&tx).await.unwrap();
    let included = blog_post.assoc(CkBlogPost::tags).contains(&tag, &tx).await.unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::tags).all(&tx)).await;
    check_relation_sql("L464", &sql);
    check("L464/1:assert", &rows.map(|r| r.contains(&tag)));
    check("L464/2:assert", &included);
    let linked = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_post_id.eq(blog_post.id))
        .filter(CkBlogPostTag::blog_id.eq(blog_post.blog_id))
        .filter(CkBlogPostTag::tag_id.eq(tag.id))
        .exists(&tx)
        .await;
    check("L465", &linked);
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association_with_autosave() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkBlogPostTag, CkTag};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_tags", "sharded_blog_posts_tags"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355), &tx).await.unwrap();
    // `blog_post.tags << Sharded::Tag.new(..)`: the unsaved tag is saved by the append.
    let tag = blog_post
        .assoc(CkBlogPost::tags)
        .create(CkTag::new().blog_id(blog_post.blog_id).name("Ruby on Rails"), &tx)
        .await
        .unwrap();
    let blog_post = blog_post.reload(&tx).await.unwrap();
    let included = blog_post.assoc(CkBlogPost::tags).contains(&tag, &tx).await.unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::tags).all(&tx)).await;
    check_relation_sql("L474", &sql);
    check("L474/1:assert", &rows.map(|r| r.contains(&tag)));
    check("L474/2:assert", &included);
    let linked = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_post_id.eq(blog_post.id))
        .filter(CkBlogPostTag::blog_id.eq(blog_post.blog_id))
        .filter(CkBlogPostTag::tag_id.eq(tag.id))
        .exists(&tx)
        .await;
    check("L475", &linked);
}

#[tokio::test]
async fn associations__test_nullify_composite_has_many_through_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkBlogPostTag};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_tags", "sharded_blog_posts_tags"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355), &tx).await.unwrap();
    let (before, sql) = capture(blog_post.related(CkBlogPost::tags).all(&tx)).await;
    check_relation_sql("L480", &sql);
    check("L480/1:refute", &before.unwrap().is_empty());
    // `blog_post.tags = []`
    blog_post.assoc(CkBlogPost::tags).replace(&[], &tx).await.unwrap();
    let after = blog_post.related(CkBlogPost::tags).all(&tx).await;
    check("L484", &relation("Sharded::Tag", &after));
    let blog_post = blog_post.reload(&tx).await.unwrap();
    let (again, sql) = capture(blog_post.related(CkBlogPost::tags).all(&tx)).await;
    check_relation_sql("L485", &sql);
    check("L485/1:assert", &again.unwrap().is_empty());
    let linked = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_post_id.eq(blog_post.id))
        .filter(CkBlogPostTag::blog_id.eq(blog_post.blog_id))
        .exists(&tx)
        .await;
    check("L486", &linked.map(|exists| !exists));
}

#[tokio::test]
async fn associations__test_save_on_parent_saves_children() {
    // `before_create { audit_logs.build .. }`: the callback builds a child that the same save
    // inserts. A chain callback is sync and returns a draft: it cannot add a record to the write.
    if gap("callback-built-children") {
        return;
    }
    unreachable!("known gap: callback-built-children");
}
#[tokio::test]
async fn associations__test_preload_grouped_queries_with_already_loaded_records() {
    // Rails L899: `book.author` is loaded, then a grouped `Preloader` over `[book, post]` and
    // both accessors, all under `assert_no_queries`: the loaded author is the available row.
    let cx = Cx::new(&["authors", "books", "posts"]).await;
    let tx = cx.tx().await;
    let book = NqBook::find(1, &tx).await.unwrap();
    let post = NqPost::find(1, &tx).await.unwrap();
    let author = NqAuthor::find(1, &tx).await.unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![book])
            .with(NqBook::author.available(vec![author.clone()]))
            .also(Preloader::on(vec![post]).with(NqPost::author.available(vec![author.clone()])))
            .run(&tx)
            .await
    })
    .await;
    let (books, posts) = loaded.unwrap();
    let (_, reads) = capture(async { (books[0].author().map(|a| a.id), posts[0].author().map(|a| a.id)) }).await;
    check("L904/1:assert_equal", &(sql.statements.len() + reads.statements.len()));
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_through_records() {
    // Rails L922: a through preload is one joined statement here (2 for the pair), Rails reads the middle rows level by level (3)
    if gap("preload-through-hops") {
        return;
    }
    unreachable!("known gap: preload-through-hops");
}

#[tokio::test]
async fn associations__test_preload_through_records_with_already_loaded_middle_record() {
    // Rails L930: the middle record is a loaded row of Rails; `Preloader::on` takes plain rows, so a loaded middle record cannot be handed in
    if gap("preload-loaded-rows") {
        return;
    }
    unreachable!("known gap: preload-loaded-rows");
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_scope() {
    if gap("association-scope") {
        return;
    }
    unreachable!("known gap: association-scope");
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_through_scope() {
    if gap("association-scope") {
        return;
    }
    unreachable!("known gap: association-scope");
}

#[tokio::test]
async fn associations__test_preload_with_through_instance_dependent_scope() {
    if gap("association-scope") {
        return;
    }
    unreachable!("known gap: association-scope");
}

#[tokio::test]
async fn associations__test_some_already_loaded_associations() {
    // Rails L1032: 5 statements need the discounts of both chains in one statement (only the first level is grouped), and 3 need a loaded level skipped
    if gap("preload-grouped-levels") {
        return;
    }
    unreachable!("known gap: preload-grouped-levels");
}

/// `PreloaderTest`'s fixtures the second-level rows read.
const SECOND_LEVEL_FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "comments"];

/// `Author.where(name: "David").includes(thinking_posts: :comments, welcome_posts: :comments)`
/// is four statements: the author, each filtered `posts` relation, and one `comments` read for
/// the posts of both (D393: the preload groups the nested loads of sibling includes).
#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope_at_second_level() {
    let cx = Cx::new(SECOND_LEVEL_FIXTURES).await;
    let tx = cx.tx().await;
    let (author, sql) = capture(async {
        ij::Author::query()
            .filter(ij::Author::name.eq("David"))
            .with(ij::Author::thinking_posts.with(ij::Post::comments))
            .with(ij::Author::welcome_posts.with(ij::Post::comments))
            .order_by(ij::Author::id)
            .first(&tx)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    check("L1110", &sql.statements.len());
    check("L1110/1:assert_equal", &sql.statements.len());
    let (_, sql) = capture(async {
        let thinking: Vec<usize> = author.thinking_posts().iter().map(|post| post.comments().len()).collect();
        let welcome: Vec<usize> = author.welcome_posts().iter().map(|post| post.comments().len()).collect();
        (thinking, welcome)
    })
    .await;
    check("L1117", &sql.statements.len());
    check("L1117/1:assert_equal", &sql.statements.len());
}

/// As above with `comments_with_extending` at the second include: another relation, the same
/// statement, so the same one `comments` read.
#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_sql_at_second_level() {
    let cx = Cx::new(SECOND_LEVEL_FIXTURES).await;
    let tx = cx.tx().await;
    let (author, sql) = capture(async {
        ij::Author::query()
            .filter(ij::Author::name.eq("David"))
            .with(ij::Author::thinking_posts.with(ij::Post::comments))
            .with(ij::Author::welcome_posts.with(ij::Post::comments_with_extending))
            .order_by(ij::Author::id)
            .first(&tx)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    check("L1131", &sql.statements.len());
    check("L1131/1:assert_equal", &sql.statements.len());
    let (_, sql) = capture(async {
        let thinking: Vec<usize> = author.thinking_posts().iter().map(|post| post.comments().len()).collect();
        let welcome: Vec<usize> = author
            .welcome_posts()
            .iter()
            .map(|post| post.comments_with_extending().len())
            .collect();
        (thinking, welcome)
    })
    .await;
    check("L1138", &sql.statements.len());
    check("L1138/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_with_grouping_sets_inverse_association() {
    if gap("inverse-of") {
        return;
    }
    unreachable!("known gap: inverse-of");
}

#[tokio::test]
async fn associations__test_preload_can_group_separate_levels() {
    if gap("instrumentation") {
        return;
    }
    unreachable!("known gap: instrumentation");
}
#[tokio::test]
async fn associations__test_preload_with_some_records_already_loaded() {
    // Rails L1333: Rails skips an association that is loaded already and passes no pool; a loaded
    // row here is another type (`post::With<..>`), which `Preloader::on` does not take
    if gap("preload-loaded-rows") {
        return;
    }
    unreachable!("known gap: preload-loaded-rows");
}

