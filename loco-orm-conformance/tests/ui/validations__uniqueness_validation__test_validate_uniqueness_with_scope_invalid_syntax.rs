// validations/uniqueness_validation_test.rb:203 `validates_uniqueness_of(:content, scope: {
// parent_id: false })` raises `ArgumentError` ("Pass a symbol or an array of symbols instead").
// `unique(scope = ..)` takes column names, and the macro rejects anything else.

use loco_orm::prelude::*;

#[model(table_name = "replies")]
pub struct Reply {
    pub id: Id<Reply>,
    #[validate(uniqueness(scope = false))]
    pub content: String,
    pub parent_id: i64,
}

fn main() {}
