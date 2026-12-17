use loco_orm::prelude::*;

// `enumerate_columns` is a bare flag: giving it a value is a compile error.
#[model(table_name = "ui_widgets", enumerate_columns = true)]
pub struct Widget {
    pub id: Id<Widget>,
}

fn main() {}
