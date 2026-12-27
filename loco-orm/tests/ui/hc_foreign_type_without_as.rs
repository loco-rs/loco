use loco_orm::prelude::*;

// `foreign_type` names the kind column of a polymorphic link: it goes with `as`.
#[model(table_name = "docs")]
#[has_many(images: Image, foreign_key = doc_id, foreign_type = imageable_type)]
pub struct Doc {
    pub id: Id<Doc>,
}

#[model(table_name = "images")]
pub struct Image {
    pub id: Id<Image>,
    pub doc_id: Option<i64>,
}

fn main() {}
