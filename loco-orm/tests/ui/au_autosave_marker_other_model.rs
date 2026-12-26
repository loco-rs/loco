// `Chain::autosave` marks a relation of the model whose chain it is.
use loco_orm::prelude::*;

#[model(table_name = "au_posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "au_eyes")]
#[has_one(iris: Iris, foreign_key = eye_id)]
pub struct Eye {
    pub id: Id<Eye>,
}

#[model(table_name = "au_irises")]
pub struct Iris {
    pub id: Id<Iris>,
    pub eye_id: Option<Id<Eye>>,
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.autosave(Eye::iris);
    }
}

fn main() {}
