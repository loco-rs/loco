use loco_orm::prelude::*;

// `singular` is a bare flag: giving it a value is a compile error.
#[model(singular = "x")]
pub struct Widget {
    pub id: Id<Widget>,
}

fn main() {}
