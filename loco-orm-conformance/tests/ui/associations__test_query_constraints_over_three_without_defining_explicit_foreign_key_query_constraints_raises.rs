// associations_test.rb: Rails derives `has_many :comments` foreign key from the owner's
// `query_constraints` and raises ArgumentError when it cannot. The foreign key is written here, and a
// `has_many` with `primary_key = (blog_id, id)` (Rails L268/L385/L400) that leaves the foreign key out over `query_constraints = (blog_id, revision, id)` does not compile.
use loco_orm::prelude::*;

#[model(table_name = "sharded_blog_posts", query_constraints = (blog_id, revision, id))]
#[has_many(comments: Comment, primary_key = (blog_id, id))]
pub struct BlogPost {
    pub id: Id<BlogPost>,
    pub blog_id: i32,
    pub revision: Option<i32>,
}

#[model(table_name = "sharded_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_post_id: i64,
}

fn main() {}
