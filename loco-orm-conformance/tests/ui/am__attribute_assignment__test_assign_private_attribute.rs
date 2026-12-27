//! `model.assign_attributes(metadata: { a: 1 })` from outside the class: `metadata=` is private.
use loco_orm::prelude::*;

mod private_writer {
    use loco_orm::prelude::*;

    #[model(primary_key = none)]
    pub struct Model {
        pub name: Option<String>,
        metadata: Option<String>,
    }
}

fn main() {
    let _ = private_writer::Model::new().set(private_writer::Model::metadata, "a");
}
