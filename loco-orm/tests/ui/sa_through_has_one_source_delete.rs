// has_many_through_associations_test.rb `test_modifying_has_many_through_has_one_reflection_should_raise`:
// the source (`Post::special`) is a `has_one`; Rails raises
// `HasManyThroughCantAssociateThroughHasOneOrManyReflection` for `delete` as well.

use loco_orm::prelude::*;

#[model(table_name = "sa_authors")]
#[has_many(posts: Post)]
#[has_many(specials: Special, through = posts, source = special)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "sa_posts")]
#[has_one(special: Special)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table_name = "sa_specials")]
pub struct Special {
    pub id: Id<Special>,
    pub post_id: Id<Post>,
}

#[allow(dead_code)]
async fn case(db: &Db, author: &Author, special: &Special) {
    let _ = author.assoc(Author::specials).delete(special, db).await;
}

fn main() {}
