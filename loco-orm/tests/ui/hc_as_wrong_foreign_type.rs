use loco_orm::prelude::*;

// The `as` side states a kind column the `#[morph_to]` field does not store.
#[model(table = "images")]
pub struct Image {
    pub id: Id<Image>,
    #[morph_to(Doc, foreign_type = imageable_class, foreign_key = imageable_identifier)]
    pub imageable: Imageable,
}

#[model(table = "docs")]
#[has_many(images: Image, as = imageable, foreign_type = imageable_type)]
pub struct Doc {
    pub id: Id<Doc>,
}

fn main() {}
