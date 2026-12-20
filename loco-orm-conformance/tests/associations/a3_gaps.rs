//! Rows of unit A3 (D127) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use loco_orm_conformance::ar::assoc::bk::BkCompany;
use loco_orm_conformance::ar::au::{
    before_iris, take_log, AuCbPerson, AuComment, AuDestroyByParentAuthor, AuDestroyByParentBook,
    AuEye, AuIris, AuReference, PostWithAfterCreate,
};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn autosave_association__test_autosave_works_even_when_other_callbacks_update_the_parent_model(
) {
    // Rails hands the new person an already stored reference; a `Graph` child is always a new
    // row, so the person gets a new one. The path under test is the same: the autosaved
    // `has_many` and the `after_create` that updates the person itself (`Chain::autosave` +
    // `after_write`, placed in that order).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let saved = Graph::create(AuCbPerson::new().set(AuCbPerson::first_name, "foo"))
        .has_many(AuCbPerson::references, AuReference::new())
        .save()
        .on(&tx)
        .await
        .expect("person");
    let reference = saved
        .related(AuCbPerson::references)
        .first()
        .on(&tx)
        .await
        .expect("read");
    check(
        "L68",
        &reference.and_then(|r| r.person_id).map(|id| *id.get()),
    );
    let person = AuCbPerson::find(saved.id).on(&tx).await.expect("person");
    check("L69", &person.first_name);
}

#[tokio::test]
async fn autosave_association__test_parent_should_save_children_record_with_foreign_key_validation_set_in_before_save_callback(
) {
    // `NewlyContractedCompany.new(name: "test")` with `before_save { new_contracts << NewContract.new }`:
    // the child's `company_id` presence rule passes because the save inserts it with the owner's key.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let company = Graph::create(
        BkCompany::new()
            .set(BkCompany::id, Id::new(16))
            .set(BkCompany::name, "test"),
    )
    .save()
    .on(&tx)
    .await;
    check("L914", &company.is_ok());
    let company = company.expect("saved");
    // L915 `assert_not_empty company.reload.new_contracts` records the relation and its SQL.
    let (rows, sql) = capture(company.related(BkCompany::new_contracts).all().on(&tx)).await;
    check_relation_sql("L915", &sql);
    assert!(
        !rows.expect("read").is_empty(),
        "the company has no new contracts"
    );
}

#[tokio::test]
async fn autosave_association__test_callbacks_firing_order_on_create() {
    // `Eye.create(iris_attributes: { color: "honey" })`: the iris is written between the two
    // `after_create` callbacks of the eye (`Chain::autosave`, D209).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_log();
    Graph::create(AuEye::new())
        .has_one(AuEye::iris, AuIris::new().set(AuIris::color, "honey"))
        .save()
        .on(&tx)
        .await
        .expect("ok");
    check(
        "L299",
        &before_iris(&take_log(), "eye:create", "iris:create"),
    );
}

#[tokio::test]
async fn autosave_association__test_callbacks_firing_order_on_update() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let eye = Graph::create(AuEye::new())
        .has_one(AuEye::iris, AuIris::new().set(AuIris::color, "honey"))
        .save()
        .on(&tx)
        .await
        .expect("ok");
    let iris = eye
        .related(AuEye::iris)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("ok");
    take_log();
    Graph::of(&eye)
        .has_one(
            AuEye::iris,
            Graph::update(iris.change().set(AuIris::color, "green")),
        )
        .save()
        .on(&tx)
        .await
        .expect("ok");
    check(
        "L305",
        &before_iris(&take_log(), "eye:update", "iris:update"),
    );
}

#[tokio::test]
async fn autosave_association__test_callbacks_firing_order_on_save() {
    // `after_save` always follows the autosave: the iris has nothing left to save at either one.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_log();
    let eye = Graph::create(AuEye::new())
        .has_one(AuEye::iris, AuIris::new().set(AuIris::color, "honey"))
        .save()
        .on(&tx)
        .await
        .expect("ok");
    let mut stack = before_iris(&take_log(), "eye:save", "iris:create");
    check("L310", &stack);
    let iris = eye
        .related(AuEye::iris)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("ok");
    Graph::of(&eye)
        .has_one(
            AuEye::iris,
            Graph::update(iris.change().set(AuIris::color, "blue")),
        )
        .save()
        .on(&tx)
        .await
        .expect("ok");
    stack.extend(before_iris(&take_log(), "eye:save", "iris:update"));
    check("L313", &stack);
}

#[tokio::test]
async fn autosave_association__test_autosave_new_record_with_after_create_callback() {
    // `post.comments.build; post.save!`: the comment is saved where `has_many` stands, so the
    // `after_create` callback (an `after_write` hook) reads it and writes `author_id`.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = Graph::create(
        PostWithAfterCreate::new()
            .set(PostWithAfterCreate::title, "Captain Murphy")
            .set(PostWithAfterCreate::body, "is back"),
    )
    .has_many(
        PostWithAfterCreate::comments,
        AuComment::new().set(AuComment::body, "foo"),
    )
    .save()
    .on(&tx)
    .await
    .expect("saved");
    let stored = PostWithAfterCreate::find(post.id)
        .on(&tx)
        .await
        .expect("stored");
    check("L1171", &stored.author_id);
}

#[tokio::test]
async fn associations__has_one_associations__test_destroyed_by_association_set_in_child_destroy_callback_on_parent_destroy(
) {
    // The book's `before_destroy` aborts unless `destroyed_by_association()`; the author's
    // `dependent: :destroy` destroys it under that flag.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = AuDestroyByParentAuthor::new()
        .set(AuDestroyByParentAuthor::name, "Test".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = AuDestroyByParentBook::new()
        .set(AuDestroyByParentBook::author_id, Some(author.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    author.destroy().on(&tx).await.unwrap();
    check(
        "L940",
        &AuDestroyByParentBook::find(book.id).on(&tx).await.is_ok(),
    );
}

#[tokio::test]
async fn associations__has_one_associations__test_destroyed_by_association_set_in_child_destroy_callback_on_replace(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = AuDestroyByParentAuthor::new()
        .set(AuDestroyByParentAuthor::name, "Test".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = AuDestroyByParentBook::new()
        .set(AuDestroyByParentBook::author_id, Some(author.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let other = AuDestroyByParentBook::new().create().on(&tx).await.unwrap();
    author
        .assoc(AuDestroyByParentAuthor::book)
        .set(&other)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L950",
        &AuDestroyByParentBook::find(book.id).on(&tx).await.is_ok(),
    );
}
