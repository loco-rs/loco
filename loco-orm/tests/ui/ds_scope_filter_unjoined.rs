use loco_orm::prelude::*;

// A `default_scope` may filter on a table it joins (`q.joins(Post::author).filter(Author::active..)`).
// Filtering on `Author` without the join is the Rails "no such column" error at run time; here the
// query's scope has not joined `Author`, so it does not compile.
#[model(table_name = "ds_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub active: bool,
}

#[model(table_name = "ds_posts", default_scope = |q| q.filter(Author::active.eq(true)))]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

fn main() {}
