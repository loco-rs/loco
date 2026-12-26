// associations_test.rb:489 `has_many :qc_deprecated_comments, query_constraints: [..]` and `belongs_to .., query_constraints: [..]`
// raise `ActiveRecord::ConfigurationError` ("Setting `query_constraints:` option on ... is not allowed. To get the same behavior, use the
// `foreign_key` option instead."). A relation takes no `query_constraints`; the model does (`#[model(query_constraints = (..))]`).

use loco_orm::prelude::*;

#[model(table_name = "blogs")]
#[has_many(qc_deprecated_posts: Post, query_constraints = (blog_id, blog_post_id))]
pub struct Blog {
    pub id: Id<Blog>,
}

#[model(table_name = "posts")]
#[belongs_to(qc_deprecated_blog: Blog, query_constraints = (blog_id, blog_post_id))]
pub struct Post {
    pub id: Id<Post>,
    pub blog_id: Option<Id<Blog>>,
}

fn main() {}
