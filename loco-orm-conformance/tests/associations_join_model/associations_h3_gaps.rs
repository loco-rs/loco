//! Unit H3 (D166): the deferred rows of `has_many_associations_test`, `has_many_through_associations_test`
//! and `associations_test` that need a feature loco-orm does not have. Each stops on a `known_gap`
//! whose slug has a row in GAPS-PP.md; the KPIs count it as not passing.
use crate::common::relation;
use loco_orm::{Member, Owner};
use loco_orm_conformance::ar::assoc::bk::BkDeveloper;
use loco_orm_conformance::ar::assoc::cb::{CbPet, CbPetTreasure};
use loco_orm_conformance::ar::assoc::f3::AuthorFavorite;
use loco_orm_conformance::ar::assoc::nq::{NqAuthor, NqBook, NqPost};
use loco_orm_conformance::ar::au::{AuAuthor, AuCategorization, AuCategory, StrictCategory};
use loco_orm_conformance::ar::cr::{CrBook, CrOrder, CrOrderAgreement, ShBlogPost, ShComment};
use loco_orm_conformance::ar::ij::{Author as IjAuthor, Comment as IjComment, Post as IjPost};
use loco_orm_conformance::oracle::{check_relation_sql, unchecked};
use loco_orm_conformance::prelude::*;

const THROUGH_FIXTURES: &[&str] = &["authors", "categories", "categorizations"];

/// `Author.first`.
async fn first_author(tx: &Transaction<'_>) -> AuAuthor {
    AuAuthor::query()
        .order(AuAuthor::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_assign_array_to_new_record_builds_join_records(
) {
    // `Category.new(name:, authors: [Author.first])`: the graph holds the join record the
    // assignment builds; `Graph::attached` counts it before any save (D209).
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let graph = Graph::create(StrictCategory::new().set(StrictCategory::name, "Fishing"))
        .through(StrictCategory::authors, Graph::of(&author));
    check("L1272", &graph.attached(StrictCategory::categorizations));
    // Saved over plain categorizations, the join row is persisted and reads back with both keys.
    // Asserted without an oracle key (D180): Rails' test stops at the in-memory size.
    let saved = Graph::create(AuCategory::new().set(AuCategory::name, "Fishing"))
        .through(AuCategory::authors, Graph::of(&author))
        .save()
        .on(&tx)
        .await
        .expect("saved");
    let joins = AuCategorization::query()
        .filter(AuCategorization::category_id.eq(saved.id))
        .all()
        .on(&tx)
        .await
        .expect("joins");
    if joins.len() != 1 || joins[0].author_id != Some(author.id) {
        panic!(
            "expected one join row for the author, found {} rows",
            joins.len()
        );
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_bang_should_raise_exception_when_join_record_has_errors(
) {
    // `Category.create!(name:, authors: [Author.first])` with an always-invalid join record:
    // one `Graph` carries the category and its author, the join's own rules fail the save (D209).
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let created = Graph::create(StrictCategory::new().set(StrictCategory::name, "Fishing"))
        .through(StrictCategory::authors, Graph::of(&author))
        .save()
        .on(&tx)
        .await;
    check_err("L1278", &created);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_bang_should_raise_exception_when_join_record_has_errors(
) {
    // `c = Category.new(.., authors: [Author.first]); c.save!`.
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let graph = Graph::create(StrictCategory::new().set(StrictCategory::name, "Fishing"))
        .through(StrictCategory::authors, Graph::of(&author));
    check_err("L1288", &graph.save().on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_returns_falsy_when_join_record_has_errors(
) {
    // `assert_not c.save`: the failed save is `false`.
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let saved = match Graph::create(StrictCategory::new().set(StrictCategory::name, "Fishing"))
        .through(StrictCategory::authors, Graph::of(&author))
        .save()
        .on(&tx)
        .await
    {
        Ok(_) => true,
        Err(Error::Validation(_)) => false,
        Err(other) => panic!("unexpected: {other}"),
    };
    check("L1298", &saved);
}

/// The pet of each join row a `check_pet!` was called with.
static CHECKED: std::sync::Mutex<Vec<Option<Id<CbPet>>>> = std::sync::Mutex::new(Vec::new());

/// `raise "No pet!" if added.pet.nil?`
fn check_pet<T>(_: Owner<'_, T>, added: Member<'_, CbPetTreasure>) -> Result<()> {
    let pet = match added {
        Member::New(values) => values.get(CbPetTreasure::pet_id),
        Member::Stored(row) => row.pet_id,
    };
    CHECKED.lock().unwrap().push(pet);
    if pet.is_none() {
        return Err(Error::aborted::<CbPetTreasure>(loco_orm::model::Op::Create));
    }
    Ok(())
}

/// The callback ran once since the last call, on a join row that holds `pet`.
fn callback_saw(pet: &CbPet) {
    let checked = std::mem::take(&mut *CHECKED.lock().unwrap());
    if checked != [Some(pet.pet_id)] {
        panic!("check_pet! was called with the pets {checked:?}");
    }
}

/// `SentientTreasure` with `before_add: :check_pet!` on the join association.
#[model(table_name = "treasures")]
#[has_many(pet_treasures: CbPetTreasure, foreign_key = treasure_id, before_add = check_pet)]
#[has_many(pets: CbPet, through = pet_treasures, source = pet)]
pub struct BeforeTreasure {
    pub id: Id<BeforeTreasure>,
    pub name: Option<String>,
}

/// `SentientTreasure` with `after_add: :check_pet!`.
#[model(table_name = "treasures")]
#[has_many(pet_treasures: CbPetTreasure, foreign_key = treasure_id, after_add = check_pet)]
#[has_many(pets: CbPet, through = pet_treasures, source = pet)]
pub struct AfterTreasure {
    pub id: Id<AfterTreasure>,
    pub name: Option<String>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks(
) {
    let cx = Cx::new(&["pets", "owners"]).await;
    let tx = cx.tx().await;
    let mochi = CbPet::find(3).on(&tx).await.unwrap();
    // `treasure = sentient_treasure.new; treasure.pets << pets(:mochi)`
    let treasure = Graph::create(BeforeTreasure::new())
        .through(BeforeTreasure::pets, Graph::of(&mochi))
        .save()
        .on(&tx)
        .await
        .unwrap();
    callback_saw(&mochi);
    let pets = treasure.related(BeforeTreasure::pets).all().on(&tx).await;
    check("L1652", &relation("Pet", &pets));
    let treasure = Graph::create(AfterTreasure::new())
        .through(AfterTreasure::pets, Graph::of(&mochi))
        .save()
        .on(&tx)
        .await
        .unwrap();
    callback_saw(&mochi);
    let pets = treasure.related(AfterTreasure::pets).all().on(&tx).await;
    check("L1652", &relation("Pet", &pets));
}

#[tokio::test]
async fn associations__test_loading_cpk_association_when_persisted_and_in_memory_differ() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .set(CrOrder::status, "paid")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = order
        .assoc(CrOrder::books)
        .create(
            CrBook::new()
                .set(CrBook::author_id, Id::new(3))
                .set(CrBook::id, 4)
                .set(CrBook::title, "Book"),
        )
        .on(&tx)
        .await
        .unwrap();
    // `order.books` holds the book it created.
    let mut books = order.assoc(CrOrder::books).collection();
    books.append(book);
    let other = CrBook::find((Id::new(3), 4)).on(&tx).await.unwrap();
    other
        .change()
        .set(CrBook::title, "A different title")
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    books.load().on(&tx).await.unwrap();
    let ids = books
        .iter()
        .flat_map(|book| [*book.author_id.get(), i64::from(book.id)]);
    check("L95", &ids.collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__test_belongs_to_association_does_not_use_parent_query_constraints_if_not_configured_to(
) {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = ShComment::find((969_142_904, 798_232_039))
        .on(&tx)
        .await
        .unwrap();
    // `comment.blog_post_by_id = BlogPost.new(blog_id: comment.blog_id, ..); comment.save`: the
    // association names `primary_key: :id`, so the new parent's `id` alone is the foreign key.
    Graph::of(&comment)
        .belongs_to(
            ShComment::blog_post_by_id,
            ShBlogPost::new()
                .set(ShBlogPost::blog_id, comment.blog_id)
                .set(ShBlogPost::title, "Following best practices"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let persisted = ShBlogPost::query()
        .filter(ShBlogPost::title.eq("Following best practices"))
        .exists()
        .on(&tx)
        .await;
    check("L299", &persisted);
    let comment = comment.reload().on(&tx).await.unwrap();
    let parent = comment
        .related(ShComment::blog_post_by_id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L300", &parent);
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    // `Sharded::Comment.new(body:).save`: both constraint columns are NULL.
    let saved = CkComment::new()
        .set(CkComment::body, "Great post! :clap:")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = blog_post
        .assoc(CkBlogPost::comments)
        .push(&saved)
        .on(&tx)
        .await
        .unwrap();
    let included = blog_post
        .assoc(CkBlogPost::comments)
        .contains(&comment)
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::comments).all().on(&tx)).await;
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
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    let (before, sql) = capture(blog_post.related(CkBlogPost::comments).all().on(&tx)).await;
    check_relation_sql("L333", &sql);
    check("L333/1:refute", &before.unwrap().is_empty());
    // `blog_post.comments = []`
    blog_post
        .assoc(CkBlogPost::comments)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    let comment = CkComment::find(Id::new(798_232_039)).on(&tx).await.unwrap();
    check("L337", &comment.blog_post_id);
    check("L338", &comment.blog_id);
    let after = blog_post.related(CkBlogPost::comments).all().on(&tx).await;
    check("L340", &relation("Sharded::Comment", &after));
    let blog_post = blog_post.reload().on(&tx).await.unwrap();
    let (again, sql) = capture(blog_post.related(CkBlogPost::comments).all().on(&tx)).await;
    check_relation_sql("L341", &sql);
    check("L341/1:assert", &again.unwrap().is_empty());
}

#[tokio::test]
async fn associations__test_assign_persisted_composite_foreign_key_belongs_to_association() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = ShComment::find((969_142_904, 798_232_039))
        .on(&tx)
        .await
        .unwrap();
    let another_blog = loco_orm_conformance::schema::s::ShardedBlog::find(Id::new(308_674_288))
        .on(&tx)
        .await
        .unwrap();
    check("L347", &another_blog.id);
    // `Sharded::BlogPost.new(title:, blog_id:).save`: `id` is generated.
    let blog_post = ShBlogPost::new()
        .set(ShBlogPost::blog_id, 308_674_288)
        .set(ShBlogPost::title, "New post")
        .create()
        .on(&tx)
        .await
        .unwrap();
    comment
        .assoc(ShComment::blog_post)
        .set(&blog_post)
        .on(&tx)
        .await
        .unwrap();
    let comment = ShComment::find((308_674_288, 798_232_039))
        .on(&tx)
        .await
        .unwrap();
    let found = comment
        .related(ShComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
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
    let comment = CkComment::find(Id::new(798_232_039)).on(&tx).await.unwrap();
    let parent = comment
        .related(CkComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L361", &parent);
    // `comment.blog_post = nil; comment.save`
    let comment = comment
        .assoc(CkComment::blog_post)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check("L364", &comment.blog_id);
    check("L365", &comment.blog_post_id);
    let parent = comment
        .related(CkComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L368", &parent);
    let comment = comment.reload().on(&tx).await.unwrap();
    let parent = comment
        .related(CkComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L369", &parent);
}

#[tokio::test]
async fn associations__test_assign_belongs_to_cpk_model_by_id_attribute() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::find((979_687_674, 885_633_525))
        .on(&tx)
        .await
        .unwrap();
    let agreement = CrOrderAgreement::new()
        .set(CrOrderAgreement::signature, "signed")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `agreement.order = order; agreement.save`: the agreement names the order by its `id` alone.
    let agreement = agreement
        .assoc(CrOrderAgreement::order)
        .set(&order)
        .on(&tx)
        .await
        .unwrap();
    let agreement = agreement.reload().on(&tx).await.unwrap();
    let found = agreement
        .related(CrOrderAgreement::order)
        .first()
        .on(&tx)
        .await
        .unwrap();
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
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    // `blog_post.comments << Sharded::Comment.new(body:)`: an unsaved record is saved by the append.
    let comment: CkComment = blog_post
        .assoc(CkBlogPost::comments)
        .create(CkComment::new().set(CkComment::body, "Great post! :clap:"))
        .on(&tx)
        .await
        .unwrap();
    let persisted = CkComment::query()
        .filter(CkComment::id.eq(comment.id))
        .exists()
        .on(&tx)
        .await;
    check("L435", &persisted);
    let included = blog_post
        .assoc(CkBlogPost::comments)
        .contains(&comment)
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::comments).all().on(&tx)).await;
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
    let comment = CkComment::find(Id::new(798_232_039)).on(&tx).await.unwrap();
    let another_blog = loco_orm_conformance::ar::kq::KqBlog::find(308_674_288)
        .on(&tx)
        .await
        .unwrap();
    check("L444", &another_blog.id);
    // `comment.blog_post = BlogPost.new(title:, blog_id: another_blog.id); comment.save`: the new parent
    // is saved first and the comment takes both halves of the link.
    Graph::of(&comment)
        .belongs_to(
            CkComment::blog_post,
            CkBlogPost::new()
                .set(CkBlogPost::title, "New post")
                .set(CkBlogPost::blog_id, i32::try_from(another_blog.id).unwrap()),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let comment = comment.reload().on(&tx).await.unwrap();
    let blog_post = comment
        .related(CkComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L450", &blog_post.is_some());
    check("L451", &blog_post);
    check("L452", &blog_post.as_ref().map(|p| p.blog_id));
    check("L453", &comment.blog_id);
    check("L454", &comment.blog_post_id);
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkBlogPostTag, CkTag};
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    let tag = CkTag::new()
        .set(CkTag::blog_id, blog_post.blog_id)
        .set(CkTag::name, "Ruby on Rails")
        .create()
        .on(&tx)
        .await
        .unwrap();
    blog_post
        .assoc(CkBlogPost::tags)
        .push(&tag)
        .on(&tx)
        .await
        .unwrap();
    let blog_post = blog_post.reload().on(&tx).await.unwrap();
    let included = blog_post
        .assoc(CkBlogPost::tags)
        .contains(&tag)
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::tags).all().on(&tx)).await;
    check_relation_sql("L464", &sql);
    check("L464/1:assert", &rows.map(|r| r.contains(&tag)));
    check("L464/2:assert", &included);
    let linked = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_post_id.eq(blog_post.id))
        .filter(CkBlogPostTag::blog_id.eq(blog_post.blog_id))
        .filter(CkBlogPostTag::tag_id.eq(tag.id))
        .exists()
        .on(&tx)
        .await;
    check("L465", &linked);
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association_with_autosave() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkBlogPostTag, CkTag};
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    // `blog_post.tags << Sharded::Tag.new(..)`: the unsaved tag is saved by the append.
    let tag = blog_post
        .assoc(CkBlogPost::tags)
        .create(
            CkTag::new()
                .set(CkTag::blog_id, blog_post.blog_id)
                .set(CkTag::name, "Ruby on Rails"),
        )
        .on(&tx)
        .await
        .unwrap();
    let blog_post = blog_post.reload().on(&tx).await.unwrap();
    let included = blog_post
        .assoc(CkBlogPost::tags)
        .contains(&tag)
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(blog_post.related(CkBlogPost::tags).all().on(&tx)).await;
    check_relation_sql("L474", &sql);
    check("L474/1:assert", &rows.map(|r| r.contains(&tag)));
    check("L474/2:assert", &included);
    let linked = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_post_id.eq(blog_post.id))
        .filter(CkBlogPostTag::blog_id.eq(blog_post.blog_id))
        .filter(CkBlogPostTag::tag_id.eq(tag.id))
        .exists()
        .on(&tx)
        .await;
    check("L475", &linked);
}

#[tokio::test]
async fn associations__test_nullify_composite_has_many_through_association() {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkBlogPostTag};
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    let blog_post = CkBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    let (before, sql) = capture(blog_post.related(CkBlogPost::tags).all().on(&tx)).await;
    check_relation_sql("L480", &sql);
    check("L480/1:refute", &before.unwrap().is_empty());
    // `blog_post.tags = []`
    blog_post
        .assoc(CkBlogPost::tags)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    let after = blog_post.related(CkBlogPost::tags).all().on(&tx).await;
    check("L484", &relation("Sharded::Tag", &after));
    let blog_post = blog_post.reload().on(&tx).await.unwrap();
    let (again, sql) = capture(blog_post.related(CkBlogPost::tags).all().on(&tx)).await;
    check_relation_sql("L485", &sql);
    check("L485/1:assert", &again.unwrap().is_empty());
    let linked = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_post_id.eq(blog_post.id))
        .filter(CkBlogPostTag::blog_id.eq(blog_post.blog_id))
        .exists()
        .on(&tx)
        .await;
    check("L486", &linked.map(|exists| !exists));
}

#[tokio::test]
async fn associations__test_save_on_parent_saves_children() {
    // `before_create { audit_logs.build .. }`: the callback builds a child that the same save inserts.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let developer = Graph::create(
        BkDeveloper::new()
            .set(BkDeveloper::name, "Bryan")
            .set(BkDeveloper::salary, 50_000),
    )
    .save()
    .on(&tx)
    .await
    .expect("saved");
    let logs = developer
        .related(BkDeveloper::audit_logs)
        .all()
        .on(&tx)
        .await;
    check("L594", &logs.map(|l| l.len()));
}
#[tokio::test]
async fn associations__test_preload_grouped_queries_with_already_loaded_records() {
    // Rails L899: `book.author` is loaded, then a grouped `Preloader` over `[book, post]` and
    // both accessors, all under `assert_no_queries`. A preloader is handed the records it need not read: the
    // author the book holds.
    let cx = Cx::new(&["authors", "books", "posts"]).await;
    let tx = cx.tx().await;
    let book = NqBook::query()
        .includes(NqBook::author)
        .find(1)
        .on(&tx)
        .await;
    let book = book.unwrap();
    let post = NqPost::find(1).on(&tx).await.unwrap();
    let author: NqAuthor = book.author().unwrap().clone();
    let book: NqBook = (*book).clone();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![book])
            .includes(NqBook::author.available(vec![author.clone()]))
            .also(
                Preloader::on(vec![post]).includes(NqPost::author.available(vec![author.clone()])),
            )
            .run()
            .on(&tx)
            .await
    })
    .await;
    let (books, posts) = loaded.unwrap();
    let (_, reads) = capture(async {
        (
            books[0].author().map(|a| a.id),
            posts[0].author().map(|a| a.id),
        )
    })
    .await;
    check(
        "L904/1:assert_equal",
        &(sql.statements.len() + reads.statements.len()),
    );
}

#[tokio::test]
async fn associations__test_preload_through_records_with_already_loaded_middle_record() {
    // Rails L930: `member.organization` is loaded (the middle level of `organization_member_details_2`),
    // then the preload reads only the last link: one statement, and no read afterwards (D449d).
    use loco_orm_conformance::ar::assoc::n1::{Member, MemberDetail};
    let cx = Cx::new(&["members", "member_details", "member_types", "organizations"]).await;
    let tx = cx.tx().await;
    let member = Member::find(1).on(&tx).await.unwrap();
    let organization = member
        .related(Member::organization)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![member.clone()])
            .includes(Member::organization_member_details_2.via_loaded(&member, &organization))
            .run()
            .on(&tx)
            .await
    })
    .await;
    check("L936/1:assert_equal", &sql.statements.len());
    let members = loaded.unwrap();
    let (mut ids, reads) = capture(async {
        members[0]
            .organization_member_details_2()
            .iter()
            .map(|d: &MemberDetail| d.id)
            .collect::<Vec<_>>()
    })
    .await;
    ids.sort();
    check("L940/0:assert_equal", &ids);
    check("L940/3:assert_equal", &reads.statements.len());
}

/// Rails L945: a scope that reads the owner (`posts_mentioning_author`). Owners whose scope renders
/// equal share one statement (david and the new "David": `LIKE '%david%'`), bob has his own.
#[tokio::test]
async fn associations__test_preload_with_instance_dependent_scope() {
    use loco_orm::Preloader;
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let david = IjAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let david2 = IjAuthor::new()
        .set(IjAuthor::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bob = IjAuthor::find(Id::new(3)).on(&tx).await.unwrap();
    IjPost::new()
        .set(IjPost::author_id, david.id)
        .set(IjPost::title, "test post")
        .set(IjPost::body, "this post is about David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    IjPost::new()
        .set(IjPost::author_id, david.id)
        .set(IjPost::title, "test post 2")
        .set(IjPost::body, "this post is also about David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![david, david2, bob])
            .includes(IjAuthor::posts_mentioning_author.order(IjPost::id.asc()))
            .run()
            .on(&tx)
            .await
    })
    .await;
    check("L960/1:assert_equal", &sql.statements.len());
    let loaded = loaded.unwrap();
    let (found, reads) = capture(async {
        loaded
            .iter()
            .map(|a| a.posts_mentioning_author().to_vec())
            .collect::<Vec<_>>()
    })
    .await;
    // `assert_predicate loaded?`: the three accessors answer without a statement.
    check("L965", &reads.statements.is_empty());
    check("L966", &reads.statements.is_empty());
    check("L967", &reads.statements.is_empty());
    // Rails sorts both sides; the post ids the test created are in order already.
    check("L969", &found[0]);
    let none = |rows: &Vec<IjPost>| -> loco_orm::Result<Vec<IjPost>> { Ok(rows.clone()) };
    check("L970", &relation("Post", &none(&found[1])));
    check("L971", &relation("Post", &none(&found[2])));
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_through_scope() {
    use loco_orm::Preloader;
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let david = IjAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let david2 = IjAuthor::new()
        .set(IjAuthor::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bob = IjAuthor::find(Id::new(3)).on(&tx).await.unwrap();
    let first = IjPost::query()
        .filter(IjPost::author_id.eq(david.id))
        .order(IjPost::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment1 = IjComment::new()
        .set(IjComment::post_id, first.id)
        .set(IjComment::body, "Hi David!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment2 = IjComment::new()
        .set(IjComment::post_id, first.id)
        .set(IjComment::body, "This comment mentions david")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![david, david2, bob])
            .includes(IjAuthor::comments_mentioning_author.order(IjComment::id.asc()))
            .run()
            .on(&tx)
            .await
    })
    .await;
    check("L981/1:assert_equal", &sql.statements.len());
    let loaded = loaded.unwrap();
    let (found, reads) = capture(async {
        loaded
            .iter()
            .map(|a| a.comments_mentioning_author().to_vec())
            .collect::<Vec<_>>()
    })
    .await;
    check("L986", &reads.statements.is_empty());
    check("L987", &reads.statements.is_empty());
    check("L988", &reads.statements.is_empty());
    let _ = (comment1, comment2);
    check("L990", &found[0]);
    let rel = |rows: &Vec<IjComment>| -> loco_orm::Result<Vec<IjComment>> { Ok(rows.clone()) };
    check("L991", &relation("Comment", &rel(&found[1])));
    check("L992", &relation("Comment", &rel(&found[2])));
}

#[tokio::test]
async fn associations__test_preload_with_through_instance_dependent_scope() {
    use loco_orm::Preloader;
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let david = IjAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let david2 = IjAuthor::new()
        .set(IjAuthor::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bob = IjAuthor::find(Id::new(3)).on(&tx).await.unwrap();
    let post = IjPost::new()
        .set(IjPost::author_id, david.id)
        .set(IjPost::title, "test post")
        .set(IjPost::body, "this post is about David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    IjPost::new()
        .set(IjPost::author_id, david.id)
        .set(IjPost::title, "test post 2")
        .set(IjPost::body, "this post is also about David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post3 = IjPost::new()
        .set(IjPost::author_id, bob.id)
        .set(IjPost::title, "test post 3")
        .set(IjPost::body, "this post is about Bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    IjComment::new()
        .set(IjComment::post_id, post.id)
        .set(IjComment::body, "hi!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    IjComment::new()
        .set(IjComment::post_id, post.id)
        .set(IjComment::body, "hello!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    IjComment::new()
        .set(IjComment::post_id, post3.id)
        .set(IjComment::body, "HI BOB!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![david, david2, bob])
            .includes(IjAuthor::comments_on_posts_mentioning_author.order(IjComment::id.asc()))
            .run()
            .on(&tx)
            .await
    })
    .await;
    check("L1018/1:assert_equal", &sql.statements.len());
    let loaded = loaded.unwrap();
    let (found, reads) = capture(async {
        loaded
            .iter()
            .map(|a| a.comments_on_posts_mentioning_author().to_vec())
            .collect::<Vec<_>>()
    })
    .await;
    check("L1023", &reads.statements.is_empty());
    check("L1024", &reads.statements.is_empty());
    check("L1025", &reads.statements.is_empty());
    check("L1027", &found[0]);
    let rel = |rows: &Vec<IjComment>| -> loco_orm::Result<Vec<IjComment>> { Ok(rows.clone()) };
    check("L1028", &relation("Comment", &rel(&found[1])));
    check("L1029", &relation("Comment", &rel(&found[2])));
}

/// Rails L1032: both chains' `discounts` read is one statement (five in all), and rows that carry
/// the `line_items` chain already need only the other chain (three). Rails' second preloader is given both chains and leaves
/// out the loaded one; a preloader here reads what it is given, so the port gives it what is missing (D6402).
#[tokio::test]
async fn associations__test_some_already_loaded_associations() {
    use loco_orm::Preloader;
    use loco_orm_conformance::ar::assoc::pl::{
        PlDiscount, PlInvoice, PlLineItem, PlLineItemDiscountApplication, PlShippingLine,
        PlShippingLineDiscountApplication,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let item_discount = PlDiscount::new()
        .set(PlDiscount::amount, 5)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let shipping_discount = PlDiscount::new()
        .set(PlDiscount::amount, 20)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let invoice = PlInvoice::new().create().on(&tx).await.unwrap();
    let line_item = PlLineItem::new()
        .set(PlLineItem::amount, 20)
        .set(PlLineItem::invoice_id, invoice.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    PlLineItemDiscountApplication::new()
        .set(PlLineItemDiscountApplication::line_item_id, line_item.id)
        .set(PlLineItemDiscountApplication::discount_id, item_discount.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let shipping_line = PlShippingLine::new()
        .set(PlShippingLine::amount, 50)
        .set(PlShippingLine::invoice_id, invoice.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    PlShippingLineDiscountApplication::new()
        .set(
            PlShippingLineDiscountApplication::shipping_line_id,
            shipping_line.id,
        )
        .set(
            PlShippingLineDiscountApplication::discount_id,
            shipping_discount.id,
        )
        .create()
        .on(&tx)
        .await
        .unwrap();

    let (loaded, sql) = capture(
        Preloader::on(vec![invoice.clone()])
            .includes(PlInvoice::line_items.includes(
                PlLineItem::discount_applications.includes(PlLineItemDiscountApplication::discount),
            ))
            .includes(
                PlInvoice::shipping_lines.includes(
                    PlShippingLine::discount_applications
                        .includes(PlShippingLineDiscountApplication::discount),
                ),
            )
            .run()
            .on(&tx),
    )
    .await;
    check("L1053", &sql.statements.len());
    let loaded = loaded.unwrap();
    let (none, reads) = capture(async {
        let invoice = &loaded[0];
        invoice.line_items()[0].discount_applications()[0]
            .discount()
            .is_some()
            && invoice.shipping_lines()[0].discount_applications()[0]
                .discount()
                .is_some()
    })
    .await;
    if !none {
        panic!("a discount was not loaded");
    }
    check("L1061", &reads.statements.len());

    // `invoice.reload` and the lazy reads of `line_items` and their discount applications; no discount
    // is read yet.
    let invoice = invoice.reload().on(&tx).await.unwrap();
    let items = invoice
        .related(PlInvoice::line_items)
        .includes(PlLineItem::discount_applications)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let applications = items[0].discount_applications().to_vec();
    // What the rows in hand lack: the shipping chain, then the discounts of both chains in one statement.
    let (loaded, sql) = capture(async {
        let invoices = Preloader::on(vec![invoice.clone()])
            .includes(PlInvoice::shipping_lines.includes(PlShippingLine::discount_applications))
            .run()
            .on(&tx)
            .await?;
        let shipping = invoices[0].shipping_lines()[0]
            .discount_applications()
            .to_vec();
        Preloader::on(applications)
            .includes(PlLineItemDiscountApplication::discount)
            .also(Preloader::on(shipping).includes(PlShippingLineDiscountApplication::discount))
            .run()
            .on(&tx)
            .await
    })
    .await;
    check("L1072", &sql.statements.len());
    let loaded = loaded.unwrap();
    let (applications, shipping) = loaded;
    let (none, reads) = capture(async {
        applications[0].discount().map(|d| d.id) == Some(item_discount.id)
            && shipping[0].discount().map(|d| d.id) == Some(shipping_discount.id)
    })
    .await;
    if !none {
        panic!("a discount was not loaded");
    }
    check("L1080", &reads.statements.len());
}

/// Rails L1110/L1131: `includes(thinking_posts: :comments, welcome_posts: :comments)` is four
/// statements (the one `comments` read serves both second-level loads).
#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope_at_second_level() {
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Author.where(name: "David").includes(thinking_posts: :comments, welcome_posts: :comments).first`:
    // authors, the two filtered posts reads, and one comments read for both second levels.
    let (author, sql) = Box::pin(capture(
        IjAuthor::query()
            .filter(IjAuthor::name.eq("David"))
            .includes(IjAuthor::thinking_posts.includes(IjPost::comments))
            .includes(IjAuthor::welcome_posts.includes(IjPost::comments))
            .order(IjAuthor::id)
            .first()
            .on(&tx),
    ))
    .await;
    check("L1110", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let (_, reads) = capture(async {
        author
            .thinking_posts()
            .iter()
            .map(|p| p.comments().len())
            .sum::<usize>()
            + author
                .welcome_posts()
                .iter()
                .map(|p| p.comments().len())
                .sum::<usize>()
    })
    .await;
    check("L1117", &reads.statements.len());
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_sql_at_second_level() {
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    // As above with `comments_with_extending` at the second include: the same statement.
    let (author, sql) = Box::pin(capture(
        IjAuthor::query()
            .filter(IjAuthor::name.eq("David"))
            .includes(IjAuthor::thinking_posts.includes(IjPost::comments))
            .includes(IjAuthor::welcome_posts.includes(IjPost::comments_with_extending))
            .order(IjAuthor::id)
            .first()
            .on(&tx),
    ))
    .await;
    check("L1131", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let (_, reads) = capture(async {
        author
            .thinking_posts()
            .iter()
            .map(|p| p.comments().len())
            .sum::<usize>()
            + author
                .welcome_posts()
                .iter()
                .map(|p| p.comments_with_extending().len())
                .sum::<usize>()
    })
    .await;
    check("L1138", &reads.statements.len());
}

#[tokio::test]
async fn associations__test_preload_with_grouping_sets_inverse_association() {
    use loco_orm_conformance::ar::assoc::Author;
    let cx = Cx::new(&["author_favorites", "authors"]).await;
    let tx = cx.tx().await;
    // `AuthorFavorite.create!(author: mary, favorite_author: bob)`, beside the row of the fixtures.
    let mary = Author::find(2).on(&tx).await.unwrap();
    let bob = Author::find(3).on(&tx).await.unwrap();
    AuthorFavorite::new()
        .set(AuthorFavorite::author_id, mary.id)
        .set(AuthorFavorite::favorite_author_id, bob.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let favorites = AuthorFavorite::query()
        .order(AuthorFavorite::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `Preloader.new(records: favorites, associations: [:author, :favorite_author])`: both
    // `belongs_to` read the one `authors` table, so one statement serves the pair.
    let (favorites, sql) = capture(async {
        Preloader::on(favorites)
            .includes(AuthorFavorite::author)
            .includes(AuthorFavorite::favorite_author)
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1151", &sql.statements.len());
    let (_, reads) = capture(async {
        let first = favorites.first().unwrap();
        (first.author().is_some(), first.favorite_author().is_some())
    })
    .await;
    check("L1156", &reads.statements.len());
}

#[tokio::test]
async fn associations__test_preload_can_group_separate_levels() {
    // Rails L1168: 3 statements. The `posts` read for Mary and Bob is one `IN (2, 3)` statement
    // shared by two levels of the tree: the planner holds the leaf `posts` read back while
    // another statement is pending, so the nested level's ask joins it (D449f).
    use loco_orm_conformance::ar::assoc::j1::{Author, AuthorFavorite};
    let cx = Cx::new(&["authors", "posts", "author_favorites"]).await;
    let tx = cx.tx().await;
    let mary = Author::find(2).on(&tx).await.unwrap();
    let bob = Author::find(3).on(&tx).await.unwrap();
    AuthorFavorite::new()
        .set(AuthorFavorite::author_id, mary.id)
        .set(AuthorFavorite::favorite_author_id, bob.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![mary])
            .includes(Author::posts)
            .includes(Author::favorite_authors.includes(Author::posts))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1168", &sql.statements.len());
    let (_, reads) = capture(async {
        let mary = loaded.first().unwrap();
        let _ = mary.posts();
        mary.favorite_authors()
            .iter()
            .map(|author| author.posts().len())
            .sum::<usize>()
    })
    .await;
    check("L1173", &reads.statements.len());
}
#[tokio::test]
async fn associations__test_preload_with_some_records_already_loaded() {
    // Rails L1333: `bob_post` carries its author, `mary_post` does not; the preloader reads one
    // author (Mary) for the pair, and neither accessor reads again. `Row::Loaded` is the row that
    // carries it (the type a preloader returns); `Row::Plain` is the other.
    use loco_orm::Row;
    use loco_orm_conformance::fixtures::posts;
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    let bob_post = IjPost::find(posts::MISC_BY_BOB).on(&tx).await.unwrap();
    let mary_post = IjPost::find(posts::MISC_BY_MARY).on(&tx).await.unwrap();
    let bob_row = Preloader::on(vec![bob_post])
        .includes(IjPost::author)
        .run()
        .on(&tx)
        .await
        .unwrap()
        .remove(0);
    check("L1339", &bob_row.author().is_some());
    unchecked(
        "L1340",
        &["refute"],
        "a plain row has no accessor for the association, loaded or not: what is loaded is in its type",
    );
    let (loaded, sql) = capture(async {
        Preloader::spec(IjPost::author)
            .over(vec![Row::Loaded(bob_row), Row::Plain(mary_post)])
            .run()
            .on(&tx)
            .await
    })
    .await;
    let rows = loaded.unwrap();
    check("L1342/1:assert_equal", &sql.statements.len());
    let (read, reads) =
        capture(async { (rows[0].author().cloned(), rows[1].author().cloned()) }).await;
    check("L1346/0:assert_same", &read.0);
    check("L1346/2:assert_equal", &read.1);
    check("L1346/5:assert_equal", &reads.statements.len());
}
