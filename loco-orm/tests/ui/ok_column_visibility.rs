//! Private and restricted fields: their column constants are there where the fields are, and one that
//! nothing names is no dead code.
#![deny(warnings)]

mod blog {
    use loco_orm::prelude::*;

    #[model]
    #[has_many(comments: Comment)]
    pub struct Post {
        id: Id<Post>,
        title: String,
        pub(crate) body: String,
        pub(super) r#type: String,
        pub(in crate::blog) note: String,
    }

    // The key is private; its model and the parent are in one module.
    #[model]
    #[belongs_to(writer: Post, foreign_key = post_id)]
    pub struct Comment {
        id: Id<Comment>,
        post_id: Id<Post>,
    }

    pub mod admin {
        use loco_orm::prelude::*;

        pub fn notes() -> Query<super::Post> {
            super::Post::filter(super::Post::note.eq("x") & super::Post::title.eq("y"))
        }
    }
}

// The key of the parent is private: the link needs no name for it.
mod shop {
    use super::blog::Post;
    use loco_orm::prelude::*;

    #[model]
    #[belongs_to(post: Post)]
    pub struct Order {
        pub id: Id<Order>,
        pub post_id: Id<Post>,
    }
}

use loco_orm::prelude::*;

fn main() {
    let _ = blog::Post::filter(blog::Post::body.eq("x") & blog::Post::r#type.eq("y"));
    let _ = blog::admin::notes();
    let _ = (blog::Post::comments, blog::Comment::writer);
    let _ = shop::Order::filter(shop::Order::post_id.gt(Id::new(1)));
}
