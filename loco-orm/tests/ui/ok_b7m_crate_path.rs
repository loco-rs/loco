// A crate that reaches the ORM through a re-export of its own names it with `crate = ..`.
mod my_reexport {
    pub use loco_orm as orm;
}

use my_reexport::orm::prelude::{Id, Uuid};

#[my_reexport::orm::prelude::model(crate = crate::my_reexport::orm, table_name = "b7m_ui_posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    #[column(generate = Uuid::new_v4)]
    pub pid: Uuid,
    #[validate(email, length(minimum = 3, message = "short"))]
    pub title: String,
}

#[my_reexport::orm::prelude::model(crate = crate::my_reexport::orm, table_name = "b7m_ui_comments", params)]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[my_reexport::orm::prelude::db_enum(crate = crate::my_reexport::orm)]
pub enum Status {
    Open,
    Closed,
}

fn main() {
    let _ = Post::new().set(Post::title, "x");
}
