// `primary_key = col` follows the target model it applies to.
use loco_orm::prelude::*;

#[model(table_name = "pk_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "pk_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[polymorphic(primary_key = name, Author)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
