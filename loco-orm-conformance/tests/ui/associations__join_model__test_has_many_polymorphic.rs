// join_model_test.rb:356 `tags(:general).taggables` raises `HasManyThroughAssociationPolymorphicSourceError`, `taggings(:welcome_general).things` the `...ThroughError`, and
// `includes(:taggable)` with a condition on another table `EagerLoadPolymorphicError`. A `through` relation over a polymorphic source or join, and an
// `eager_load` of a polymorphic field, do not compile.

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
#[has_many(things: Post, through = taggable)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Post)]
    pub taggable: Taggable,
}

async fn load(tag: &Tag, db: &Db) -> Result<()> {
    tag.related(Tag::taggings).eager_load(Tagging::taggable).all().on(db).await?;
    Ok(())
}

fn main() {}
