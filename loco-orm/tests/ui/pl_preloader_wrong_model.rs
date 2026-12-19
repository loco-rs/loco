// The relations of a preloader belong to the model whose rows it holds.
use loco_orm::prelude::*;

#[model(table_name = "pl_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "pl_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

fn main() {
    let authors: Vec<Author> = Vec::new();
    let _ = Preloader::on(authors).includes(Post::author);
}
