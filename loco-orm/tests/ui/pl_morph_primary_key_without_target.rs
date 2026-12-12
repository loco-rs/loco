// `primary_key = col` follows the target model it applies to.
use loco_orm::prelude::*;

#[model(table = "pk_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "pk_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[morph_to(primary_key = name, Author)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
