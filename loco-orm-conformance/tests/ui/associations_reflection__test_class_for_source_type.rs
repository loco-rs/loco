// reflection_test.rb:541 `has_many :tagged_posts, through: :taggings, source_type: Post` raises `ArgumentError` ("A class was
// passed to `:source_type` but we are expecting a string."): the option takes one kind of value and refuses the other.
// `source_type` of a relation is a type; a string is the value it refuses.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<i64>,
    #[polymorphic(Post)]
    pub taggable: Taggable,
}

#[model(table_name = "tags")]
#[has_many(taggings: Tagging, foreign_key = tag_id)]
#[has_many(tagged_posts: Post, through = taggings, source = taggable, source_type = "Post")]
pub struct Tag {
    pub id: Id<Tag>,
}

fn main() {}
