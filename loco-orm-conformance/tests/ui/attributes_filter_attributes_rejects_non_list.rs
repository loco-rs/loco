// filter_attributes_test.rb: `filter_attributes` is an opt-in model option, either bare
// (the process-wide default) or a list of `AttrFilter`s. A string instead of a list, or a list
// whose element is not an `AttrFilter`, does not compile.

use loco_orm::prelude::*;

#[model(table_name = "books", filter_attributes = "title")]
pub struct Book {
    pub id: Id<Book>,
    pub title: Option<String>,
}

#[model(table_name = "pens", filter_attributes = ["title"])]
pub struct Pen {
    pub id: Id<Pen>,
    pub title: Option<String>,
}

fn main() {}
