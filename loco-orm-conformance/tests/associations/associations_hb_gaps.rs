//! Rows of unit HB (D218) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_for_composite_primary_key(
) {
    // Rails L369: composite-key-relations
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_explicit_composite_primary_key(
) {
    // Rails L378: composite-key-relations
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_reload_association_on_model_with_query_constraints_when_foreign_key_changes(
) {
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
    use loco_orm_conformance::schema::s::ShardedBlog;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let blog = ShardedBlog::new().create(&tx).await.unwrap();
    let blog_id = i32::try_from(*blog.id.get()).unwrap();
    let blog_post = CkBlogPost::new().blog_id(blog_id).create(&tx).await.unwrap();
    let comment = CkComment::new().blog_id(Some(blog_id)).create(&tx).await.unwrap();
    // `comment.blog_post` (nothing yet), then `comment.blog_post_id = blog_post.id`: the
    // association follows the foreign key.
    let comment = comment
        .change()
        .blog_post_id(Some(blog_post.id))
        .update(&tx)
        .await
        .unwrap();
    let found = comment.related(CkComment::blog_post).first(&tx).await.unwrap();
    check("L434", &found);
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_add_callback() {
    // Rails L113: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_before_add_called_before_save() {
    // Rails L124: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_after_add_called_after_save() {
    // Rails L145: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_remove_callback() {
    // Rails L159: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_does_not_fire_callbacks_on_clear() {
    // Rails L172: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_callbacks_for_save_on_parent() {
    // Rails L186: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_habtm() {
    // Rails L1124: association-scope-includes
    if gap("association-scope-includes") {
        return;
    }
    unreachable!("known gap: association-scope-includes");
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_has_many_and_habtm() {
    // Rails L1133: association-scope-includes
    if gap("association-scope-includes") {
        return;
    }
    unreachable!("known gap: association-scope-includes");
}

#[tokio::test]
async fn associations__eager__test_including_associations_with_extensions_and_an_instance_dependent_scope_is_supported(
) {
    // Rails L1555: association-scope-owner-preload
    if gap("association-scope-owner-preload") {
        return;
    }
    unreachable!("known gap: association-scope-owner-preload");
}

#[tokio::test]
async fn associations__extension__test_extension_with_scopes() {
    // Rails L36: association-extensions
    if gap("association-extensions") {
        return;
    }
    unreachable!("known gap: association-extensions");
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_error() {
    // Rails L278: restrict-with-error
    if gap("restrict-with-error") {
        return;
    }
    unreachable!("known gap: restrict-with-error");
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_many() {
    // Rails L130: morph-optional
    if gap("morph-optional") {
        return;
    }
    unreachable!("known gap: morph-optional");
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_one() {
    // Rails L136: morph-optional
    if gap("morph-optional") {
        return;
    }
    unreachable!("known gap: morph-optional");
}

#[tokio::test]
async fn associations__join_model__test_create_associate_when_adding_to_has_many_through() {
    // Rails L500: relation-unloaded-sql
    if gap("relation-unloaded-sql") {
        return;
    }
    unreachable!("known gap: relation-unloaded-sql");
}

#[tokio::test]
async fn associations__join_model__test_adding_to_has_many_through_should_return_self() {
    // Rails L553: collection-proxy
    if gap("collection-proxy") {
        return;
    }
    unreachable!("known gap: collection-proxy");
}

#[tokio::test]
async fn associations__join_model__test_deleting_by_integer_id_from_has_many_through() {
    // Rails L609: collection-proxy
    if gap("collection-proxy") {
        return;
    }
    unreachable!("known gap: collection-proxy");
}

#[tokio::test]
async fn habtm_destroy_order__test_may_not_delete_a_lesson_with_students() {
    // Rails L8: hook-reads-association
    if gap("hook-reads-association") {
        return;
    }
    unreachable!("known gap: hook-reads-association");
}

#[tokio::test]
async fn habtm_destroy_order__test_not_destroying_a_student_with_lessons_leaves_student_lesson_association_intact(
) {
    // Rails L31: hook-reads-association
    if gap("hook-reads-association") {
        return;
    }
    unreachable!("known gap: hook-reads-association");
}

#[tokio::test]
async fn habtm_destroy_order__test_not_destroying_a_lesson_with_students_leaves_student_lesson_association_intact(
) {
    // Rails L50: hook-reads-association
    if gap("hook-reads-association") {
        return;
    }
    unreachable!("known gap: hook-reads-association");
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
