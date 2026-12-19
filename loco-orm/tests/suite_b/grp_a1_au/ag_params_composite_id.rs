//! `#[model(.., params)]` on a composite-key model whose key includes a column named `id` (unit
//! AG): the generated `<Model>Params` has one `id`, the whole key, not a second `id` for the
//! column. The model compiling is the regression (it was E0124/E0062/E0592).

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;

/// Keyed by `(author_id, id)`, with `params`.
#[model(table_name = "ag_pc_chapters", primary_key = (author_id, id), params)]
pub struct Chapter {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
}

#[test]
fn params_carry_the_key_once_and_the_other_columns() {
    let params = ChapterParams::new().author_id(7).title("One");
    assert_eq!(params.id, None);
    assert_eq!(params.author_id, Some(7));
    assert_eq!(params.title, Some(Some("One".to_owned())));
    assert_eq!(params.destroy, None);
}
