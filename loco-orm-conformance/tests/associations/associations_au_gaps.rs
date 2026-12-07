//! Rows of unit AU (D209) triaged to a known gap (associations); see GAPS-PP.
#![allow(non_snake_case)]
use crate::common::gap;
use loco_orm_conformance::ar::assoc::f1;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__belongs_to_associations__test_save_of_record_with_loaded_belongs_to() {
    // associations/belongs_to_associations_test.rb:1198: `includes(:x).find(id).save!` after the loaded target was deleted must not raise: a typed record holds no loaded target for `save` to visit, so this holds by type, but the row needs Account/Firm/Club models with `with(..)` loads and a delete; not ported.
    if gap("autosave-loaded-target") {
        return;
    }
    unreachable!("known gap: autosave-loaded-target");
}

#[tokio::test]
async fn associations__callbacks__test_dont_add_if_before_callback_raises_exception() {
    // associations/callbacks_test.rb:197: the recorded values are the unloaded relation `david.unchangeable_posts` with its SQL (`assert_not_includes`).
    if gap("relation-unloaded-sql") {
        return;
    }
    unreachable!("known gap: relation-unloaded-sql");
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destroy_associations_destroys_multiple_associations() {
    // associations/has_and_belongs_to_many_associations_test.rb:493: `george.destroy_associations` is a Ruby-visible internal that removes the join rows of every habtm; the typed form is `clear` per relation, and the row asserts the internal call.
    if gap("destroy-associations") {
        return;
    }
    unreachable!("known gap: destroy-associations");
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_validate_false_does_not_run_associated_validation_callbacks_on_create() {
    // associations/has_and_belongs_to_many_associations_test.rb:865: `treasure.rich_people << rich_person` on a new treasure, then `valid?` and `rich_people.size`: the row asserts the in-memory target and that the associated record's validation callbacks did not run.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_validate_false_does_not_run_associated_validation_callbacks_on_update() {
    // associations/has_and_belongs_to_many_associations_test.rb:876: `treasure.rich_people << rich_person` on a new treasure, then `valid?` and `rich_people.size`: the row asserts the in-memory target and that the associated record's validation callbacks did not run.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_one_associations__test_save_of_record_with_loaded_has_one() {
    // associations/has_one_associations_test.rb:552: `includes(:x).find(id).save!` after the loaded target was deleted must not raise: a typed record holds no loaded target for `save` to visit, so this holds by type, but the row needs Account/Firm/Club models with `with(..)` loads and a delete; not ported.
    if gap("autosave-loaded-target") {
        return;
    }
    unreachable!("known gap: autosave-loaded-target");
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_autosave_with_primary_key_manually_set() {
    // associations/has_one_associations_test.rb:760: `author.post = post` on a new `Author(id: 33)` then `save` and `reload.post`: portable as `Graph::create(author).has_one(..)` over the Author/Post models, which are not built; not ported.
    if gap("autosave-loaded-target") {
        return;
    }
    unreachable!("known gap: autosave-loaded-target");
}

#[tokio::test]
async fn associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_create_wont_cache_association_so_fetching_after_transaction_commit_works() {
    // associations/has_one_associations_test.rb:813: `assert_queries_count(6)` around a `Chef.create` with a polymorphic has_one that touches: the statement count of the in-memory create is the assertion.
    if gap("touch-statement-count") {
        return;
    }
    unreachable!("known gap: touch-statement-count");
}

#[tokio::test]
async fn associations__has_one_through_associations__test_save_of_record_with_loaded_has_one_through() {
    // associations/has_one_through_associations_test.rb:305: `includes(:x).find(id).save!` after the loaded target was deleted must not raise: a typed record holds no loaded target for `save` to visit, so this holds by type, but the row needs Account/Firm/Club models with `with(..)` loads and a delete; not ported.
    if gap("autosave-loaded-target") {
        return;
    }
    unreachable!("known gap: autosave-loaded-target");
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_one_on_new_record() {
    // associations/join_model_test.rb:145: `post.tagging = tagging` on a new post (a polymorphic has_one assigned in memory), then `tagging.taggable` read from the assigned object.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_should_not_be_autosaved() {
    // associations/nested_through_associations_test.rb:602: `c.post_taggings.to_a` on a new `Categorization` reads a through from the in-memory `author` target of an unsaved record.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn reflection__test_reflect_on_all_autosave_associations() {
    // reflection_test.rb:265: `Pirate.reflect_on_all_autosave_associations` compared with a filter of `reflect_on_all_associations`: the relation list is not enumerable at runtime here.
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_default_association_validation() {
    // reflection_test.rb:495: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_always_validate_association_if_explicit() {
    // reflection_test.rb:502: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_validate_association_if_autosave() {
    // reflection_test.rb:508: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_never_validate_association_if_explicit() {
    // reflection_test.rb:514: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assigning_an_association_doesn_t_result_in_duplicate_objects() {
    // `post.comments = [post.comments.build(body:)]; post.save!`: the built comment is attached to
    // one graph and saved once.
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = f1::Post::new().title("title").body("body").create(&tx).await.expect("post");
    Graph::of(&post)
        .has_many(f1::Post::comments, f1::Comment::new().body("body"))
        .save(&tx)
        .await
        .expect("saved");
    check("L1686", &post.related(f1::Post::comments).count(&tx).await.expect("count"));
    check(
        "L1687",
        &f1::Comment::query()
            .filter(f1::Comment::post_id.eq(post.id))
            .count(&tx)
            .await
            .expect("count"),
    );
    let last = f1::Comment::query()
        .order_by(f1::Comment::id)
        .last(&tx)
        .await
        .expect("last")
        .expect("a comment");
    check("L1688", &last.post_id);
}
