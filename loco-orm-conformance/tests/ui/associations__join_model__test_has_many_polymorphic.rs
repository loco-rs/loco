// join_model_test.rb:356 `tags(:general).taggables` raises `HasManyThroughAssociationPolymorphicSourceError` (and `taggings(:welcome_general).things` the `...ThroughError`). A `through` relation whose source is
// a `morph_to` is rejected when the model compiles.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "tags")]
#[has_many(taggings: Tagging)]
#[has_many(taggables: Post, through = taggings, source = taggable)]
pub struct Tag {
    pub id: Id<Tag>,
}

#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Post)]
    pub taggable: Taggable,
}

fn main() {}
