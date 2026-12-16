// `primary_key = col` references a target by that column's text: the column is a `String`.
use loco_orm::prelude::*;

#[model(table_name = "pk_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub rank: i64,
}

#[model(table_name = "pk_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[polymorphic(Author, primary_key = rank)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
