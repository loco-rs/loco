// has_many_associations_test.rb `test_modifying_a_through_a_has_many_should_raise`: Rails raises
// `HasManyThroughCantAssociateThroughHasOneOrManyReflection`. `comments` goes through `posts`
// and its source (`Post::comments`) is a `has_many`: the writers do not exist.

use loco_orm::prelude::*;

#[model(table_name = "sa_authors")]
#[has_many(posts: Post)]
#[has_many(comments: Comment, through = posts, source = comments)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "sa_posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table_name = "sa_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[allow(dead_code)]
async fn case(db: &Db, author: &Author, comment: &Comment) {
    let _ = author.assoc(Author::comments).push(comment, db).await;
}

fn main() {}
